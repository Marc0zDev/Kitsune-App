//! Daemon do wallpaper: roda em segundo plano, toca o vídeo e aplica o estilo da barra.
#![windows_subsystem = "windows"]

mod image;
mod layout;
mod log;
mod player;
mod skins;
mod surface;
mod tray;

use core_win32::{
    Config, TaskbarStyle,
    config::{beside_exe, is_image},
    ipc, is_fullscreen_active, set_taskbar_style,
    taskbar::restore_taskbar,
};
use image::Image;
use log::log;
use player::{Player, WM_MEDIA_EVENT};
use skins::Skins;
use std::{
    cell::RefCell,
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

pub enum Event {
    Reload,
    Media { event: u32, code: u32 },
    Tray(usize),
    DisplayChanged,
    ExplorerRestarted,
    SkinMoved,
    Quit,
}

thread_local! {
    /// Preenchida pela `wndproc` e esvaziada pelo laço principal.
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

pub fn push_event(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push(event));
}

fn main() -> Result<()> {
    unsafe {
        // Instância única; o handle vive até o processo terminar.
        let _mutex = CreateMutexW(None, false, w!("Local\\Kitsune.Daemon"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }

        log::start();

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
            let wait = app.update_skins().min(CHECK_INTERVAL);
            let handles = [frame_timer];
            MsgWaitForMultipleObjectsEx(
                Some(if rendering { &handles } else { &[] }),
                // +1: acordar um instante antes da hora faria uma volta à toa.
                wait.as_millis() as u32 + 1,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }

        app.shutdown();
        MFShutdown()
    }
}

enum Wallpaper {
    Video(Player),
    Image(Image),
}

struct App {
    control: HWND,
    config: Config,
    wallpaper: Option<Wallpaper>,
    skins: Option<Skins>,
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
        let skins = Skins::new()
            .inspect_err(|e| log(&format!("skins indisponíveis: {e}")))
            .ok();
        let mut app = Self {
            control,
            config,
            wallpaper: None,
            skins,
            tray,
            paused_by_user: false,
            fullscreen: false,
        };
        app.start_wallpaper();
        app.reload_skins();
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
            Event::DisplayChanged => {
                self.start_wallpaper();
                self.reload_skins();
            }
            Event::ExplorerRestarted => {
                self.start_wallpaper();
                if self.styles_taskbar() {
                    self.apply_taskbar();
                }
            }
            Event::SkinMoved => {
                if let Some(skins) = &self.skins {
                    skins.save_positions();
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

        if old.wallpaper_path != self.config.wallpaper_path || self.wallpaper.is_none() {
            self.start_wallpaper();
        } else if (old.fit, old.muted) != (self.config.fit, self.config.muted) {
            self.update_wallpaper_options();
        }
        // Sempre, para o "Aplicar" também recarregar skins editadas no disco.
        self.reload_skins();

        if self.styles_taskbar() {
            self.apply_taskbar();
        } else if (old.taskbar_style, old.taskbar_opacity) != (TaskbarStyle::Normal, 255) {
            self.restore_taskbar();
        }
        self.check();
    }

    fn reload_skins(&mut self) {
        if let Some(skins) = &mut self.skins {
            skins.reload(&self.config);
        }
    }

    /// (Re)cria o wallpaper do zero; sem nenhum configurado, só remove o atual.
    fn start_wallpaper(&mut self) {
        self.wallpaper = None;
        let Some(path) = self.config.wallpaper_path.clone() else {
            return self.status("sem wallpaper");
        };
        let created = if is_image(&path) {
            Image::new(&path, self.config.fit).map(Wallpaper::Image)
        } else {
            Player::new(self.control, &path, &self.config).map(Wallpaper::Video)
        };
        match created {
            Ok(wallpaper) => {
                self.wallpaper = Some(wallpaper);
                self.update_pause();
                self.status("rodando");
            }
            Err(e) => self.fail(&format!("falha ao abrir o wallpaper: {e}")),
        }
    }

    fn update_wallpaper_options(&mut self) {
        let result = match (&mut self.wallpaper, &self.config.wallpaper_path) {
            (Some(Wallpaper::Video(player)), _) => player.set_options(&self.config),
            (Some(Wallpaper::Image(image)), Some(path)) => image.draw(path, self.config.fit),
            _ => Ok(()),
        };
        if let Err(e) = result {
            log(&format!("falha ao mudar as opções do wallpaper: {e}"));
        }
    }

    fn check(&mut self) {
        self.fullscreen = self.config.pause_on_fullscreen && is_fullscreen_active();
        self.update_pause();
        if let Some(skins) = &self.skins {
            skins.keep_on_desktop();
        }
    }

    fn update_pause(&mut self) {
        let paused = self.paused_by_user || self.fullscreen;
        if let Some(Wallpaper::Video(player)) = &mut self.wallpaper
            && let Err(e) = player.set_paused(paused)
        {
            log(&format!("falha ao pausar/retomar: {e}"));
        }
    }

    /// Devolve se o vídeo precisa de novas chamadas em breve.
    fn render(&mut self) -> bool {
        let Some(Wallpaper::Video(player)) = &mut self.wallpaper else {
            return false;
        };
        if !player.needs_render() {
            return false;
        }
        if let Err(e) = player.render() {
            // Ex.: driver de vídeo reiniciado. Se a janela morreu, o Explorer está voltando
            // e `ExplorerRestarted` recria tudo.
            let alive = player.surface.is_alive();
            self.fail(&format!("falha ao desenhar: {e}"));
            if alive {
                self.start_wallpaper();
            }
        }
        self.wallpaper.is_some()
    }

    /// Atualiza as skins na hora certa; devolve quanto falta para a próxima.
    fn update_skins(&mut self) -> Duration {
        self.skins
            .as_mut()
            .and_then(Skins::update)
            .map_or(CHECK_INTERVAL, |next| {
                next.saturating_duration_since(Instant::now())
            })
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
        self.wallpaper = None;
        self.status(message);
    }

    fn shutdown(mut self) {
        self.wallpaper = None;
        if let Some(skins) = &self.skins {
            skins.save_positions();
        }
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
    push_event(event);
    LRESULT(0)
}
