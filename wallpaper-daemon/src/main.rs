//! Daemon do wallpaper: roda em segundo plano, toca o vídeo e aplica o estilo da barra.
#![windows_subsystem = "windows"]

mod layout;
mod player;
mod tray;

use core_win32::{
    Config, TaskbarStyle, config::beside_exe, ipc, is_fullscreen_active, set_taskbar_style,
    taskbar::restore_taskbar,
};
use player::{Player, WM_MEDIA_EVENT};
use std::{
    cell::RefCell,
    fs::File,
    io::Write,
    process::Command,
    time::{Duration, Instant},
};
use tray::{CMD_CONFIGURE, CMD_QUIT, CMD_TOGGLE_PAUSE, Tray, WM_TRAY};
use windows::{
    Win32::{
        Foundation::*,
        Media::MediaFoundation::*,
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx},
            LibraryLoader::GetModuleHandleW,
            Threading::*,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{Result, w},
};

/// Intervalo das checagens de tela cheia e de janela viva.
const CHECK_INTERVAL: Duration = Duration::from_millis(500);
/// Espera entre consultas por um quadro novo, em unidades de 100 ns (4 ms).
const FRAME_POLL: i64 = 40_000;

enum Event {
    Reload,
    Media { event: u32, code: u32 },
    Tray(usize),
    DisplayChanged,
    ExplorerRestarted,
    Quit,
}

thread_local! {
    /// Preenchida pela `wndproc` e esvaziada pelo laço principal.
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static LOG: RefCell<Option<File>> = const { RefCell::new(None) };
}

fn log(message: &str) {
    LOG.with_borrow_mut(|file| {
        if let Some(file) = file {
            let _ = writeln!(file, "{message}");
        }
    });
}

fn main() -> Result<()> {
    unsafe {
        // Instância única; o handle vive até o processo terminar.
        let _mutex = CreateMutexW(None, false, w!("Local\\Kitsune.Daemon"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }

        let log_file = beside_exe("daemon.log").and_then(File::create).ok();
        LOG.with_borrow_mut(|file| *file = log_file);

        let result = run();
        if let Err(e) = &result {
            log(&format!("erro fatal: {e}"));
        }
        result
    }
}

unsafe fn run() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;

        let control = create_control_window()?;
        let frame_timer = CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )?;

        let first_run = Config::path().is_ok_and(|path| !path.exists());
        let mut app = App::new(control);
        if first_run {
            app.open_config();
        }

        let mut next_check = Instant::now();
        'main: loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            for event in EVENTS.take() {
                if matches!(event, Event::Quit) {
                    break 'main;
                }
                app.handle(event);
            }
            if Instant::now() >= next_check {
                app.check();
                next_check = Instant::now() + CHECK_INTERVAL;
            }

            let rendering = app.render();
            if rendering {
                SetWaitableTimer(frame_timer, &-FRAME_POLL, 0, None, None, false)?;
            }
            let handles = [frame_timer];
            MsgWaitForMultipleObjectsEx(
                Some(if rendering { &handles } else { &[] }),
                CHECK_INTERVAL.as_millis() as u32,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }

        app.shutdown();
        MFShutdown()
    }
}

struct App {
    control: HWND,
    config: Config,
    player: Option<Player>,
    tray: Option<Tray>,
    paused_by_user: bool,
    fullscreen: bool,
}

impl App {
    fn new(control: HWND) -> Self {
        let config = Config::load().unwrap_or_else(|e| {
            log(&format!("config.json inválido, usando o padrão: {e}"));
            Config::default()
        });
        let tray = Tray::new(control)
            .inspect_err(|e| log(&format!("bandeja indisponível: {e}")))
            .ok();
        let mut app = Self {
            control,
            config,
            player: None,
            tray,
            paused_by_user: false,
            fullscreen: false,
        };
        app.start_player();
        if app.styles_taskbar() {
            app.apply_taskbar();
        }
        app
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Reload => self.reload(),
            Event::Media { event, code } if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 => {
                self.fail(&format!("não foi possível tocar o vídeo (0x{code:08X})"));
            }
            Event::Media { .. } => {}
            Event::Tray(CMD_CONFIGURE) => self.open_config(),
            Event::Tray(CMD_TOGGLE_PAUSE) => {
                self.paused_by_user = !self.paused_by_user;
                if let Some(tray) = &self.tray {
                    tray.set_paused(self.paused_by_user);
                }
                self.update_pause();
            }
            Event::Tray(_) | Event::Quit => {}
            Event::DisplayChanged => self.start_player(),
            Event::ExplorerRestarted => {
                self.start_player();
                if self.styles_taskbar() {
                    self.apply_taskbar();
                }
            }
        }
    }

    fn reload(&mut self) {
        let new = match Config::load() {
            Ok(config) => config,
            Err(e) => return log(&format!("config.json inválido, mantendo o atual: {e}")),
        };
        let old = std::mem::replace(&mut self.config, new);

        if old.video_path != self.config.video_path || self.player.is_none() {
            self.start_player();
        } else if let Some(player) = &mut self.player
            && let Err(e) = player.set_options(&self.config)
        {
            log(&format!("falha ao mudar as opções do vídeo: {e}"));
        }

        if self.styles_taskbar() {
            self.apply_taskbar();
        } else if (old.taskbar_style, old.taskbar_opacity) != (TaskbarStyle::Normal, 255) {
            self.restore_taskbar();
        }
        self.check();
    }

    /// (Re)cria o player do zero; sem vídeo configurado, só remove o atual.
    fn start_player(&mut self) {
        self.player = None;
        let Some(video) = self.config.video_path.clone() else {
            return self.status("sem vídeo");
        };
        match Player::new(self.control, &video, &self.config) {
            Ok(player) => {
                self.player = Some(player);
                self.update_pause();
                self.status("rodando");
            }
            Err(e) => self.fail(&format!("falha ao iniciar o vídeo: {e}")),
        }
    }

    fn check(&mut self) {
        self.fullscreen = self.config.pause_on_fullscreen && is_fullscreen_active();
        self.update_pause();
    }

    fn update_pause(&mut self) {
        let paused = self.paused_by_user || self.fullscreen;
        if let Some(player) = &mut self.player
            && let Err(e) = player.set_paused(paused)
        {
            log(&format!("falha ao pausar/retomar: {e}"));
        }
    }

    /// Devolve se o player precisa de novas chamadas em breve.
    fn render(&mut self) -> bool {
        let Some(player) = &mut self.player else {
            return false;
        };
        if !player.needs_render() {
            return false;
        }
        if let Err(e) = player.render() {
            // Ex.: driver de vídeo reiniciado. Se a janela morreu, o Explorer está voltando
            // e `ExplorerRestarted` recria tudo.
            let alive = player.is_alive();
            self.fail(&format!("falha ao desenhar: {e}"));
            if alive {
                self.start_player();
            }
        }
        self.player.is_some()
    }

    fn styles_taskbar(&self) -> bool {
        (self.config.taskbar_style, self.config.taskbar_opacity) != (TaskbarStyle::Normal, 255)
    }

    fn apply_taskbar(&self) {
        if let Err(e) = set_taskbar_style(self.config.taskbar_style, self.config.taskbar_opacity) {
            log(&format!("falha ao estilizar a barra: {e}"));
        }
    }

    fn restore_taskbar(&self) {
        if let Err(e) = restore_taskbar() {
            log(&format!("falha ao restaurar a barra: {e}"));
        }
    }

    fn open_config(&self) {
        let opened = beside_exe("config-ui.exe").and_then(|exe| Command::new(exe).spawn());
        if let Err(e) = opened {
            log(&format!("falha ao abrir o config-ui.exe: {e}"));
        }
    }

    fn status(&self, status: &str) {
        log(status);
        if let Some(tray) = &self.tray {
            tray.set_status(status);
        }
    }

    fn fail(&mut self, message: &str) {
        self.player = None;
        self.status(message);
    }

    fn shutdown(mut self) {
        self.player = None;
        if self.styles_taskbar() {
            self.restore_taskbar();
        }
    }
}

/// Janela oculta de nível superior: janelas message-only não recebem os avisos do sistema.
unsafe fn create_control_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(control_wndproc),
            hInstance: instance,
            lpszClassName: ipc::DAEMON_CLASS,
            ..Default::default()
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            ipc::DAEMON_CLASS,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

unsafe extern "system" fn control_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    thread_local! {
        static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    }
    let event = match msg {
        ipc::WM_RELOAD => Event::Reload,
        WM_MEDIA_EVENT => Event::Media {
            event: wparam.0 as u32,
            code: lparam.0 as u32,
        },
        WM_TRAY if wparam.0 == CMD_QUIT => Event::Quit,
        WM_TRAY => Event::Tray(wparam.0),
        WM_CLOSE => Event::Quit,
        WM_DISPLAYCHANGE => Event::DisplayChanged,
        _ if msg == TASKBAR_CREATED.with(|m| *m) => Event::ExplorerRestarted,
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    };
    EVENTS.with_borrow_mut(|events| events.push(event));
    LRESULT(0)
}
