//! Lê do Windows os valores das measures.

use core_win32::skin::{Measure, MeasureKind};
use std::time::Instant;
use windows::{
    Win32::{
        Foundation::FILETIME,
        Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx},
        NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            SystemInformation::{
                GetLocalTime, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
            },
            Threading::GetSystemTimes,
        },
    },
    core::{HSTRING, PCWSTR},
};

#[derive(Clone, Debug, Default)]
pub struct Value {
    pub number: f64,
    pub text: Option<String>,
    pub min: f64,
    pub max: f64,
}

impl Value {
    /// Posição entre o mínimo e o máximo, de 0 a 1.
    pub fn fraction(&self) -> f64 {
        let range = self.max - self.min;
        if range <= 0.0 {
            0.0
        } else {
            ((self.number - self.min) / range).clamp(0.0, 1.0)
        }
    }

    fn number(number: f64, max: f64) -> Self {
        Self {
            number,
            max,
            ..Self::default()
        }
    }

    fn text(text: String) -> Self {
        // Permite usar `%H` e afins em fórmulas.
        Self {
            number: text.trim().parse().unwrap_or(0.0),
            text: Some(text),
            min: 0.0,
            max: 1.0,
        }
    }
}

/// Memória entre leituras, para as measures que são uma diferença.
#[derive(Default)]
pub struct State {
    cpu: Option<(u64, u64)>,
    net: Option<(u64, Instant)>,
    peak: f64,
}

pub fn sample(measures: &[Measure], states: &mut [State]) -> Vec<Value> {
    let mut values: Vec<Value> = Vec::with_capacity(measures.len());
    for (measure, state) in measures.iter().zip(states) {
        // Uma fórmula enxerga as measures que vêm antes dela, como no Rainmeter.
        let mut value = read(&measure.kind, state, &|name| {
            let index = measures.iter().position(|m| m.name == name);
            index.and_then(|i| values.get(i)).map_or(0.0, |v| v.number)
        });
        value.min = measure.min.unwrap_or(value.min);
        value.max = measure.max.unwrap_or(value.max);
        if measure.invert {
            value.number = value.max - value.number + value.min;
        }
        if !measure.substitute.is_empty() {
            let mut text = value
                .text
                .take()
                .unwrap_or_else(|| value.number.to_string());
            for (from, to) in &measure.substitute {
                text = text.replace(from, to);
            }
            value.text = Some(text);
        }
        values.push(value);
    }
    values
}

fn read(kind: &MeasureKind, state: &mut State, lookup: &dyn Fn(&str) -> f64) -> Value {
    match kind {
        MeasureKind::Time { format } => Value::text(format_time(format)),
        MeasureKind::Cpu => Value::number(cpu_percent(state), 100.0),
        MeasureKind::PhysicalMemory { total } => {
            let m = memory();
            used_or_total(m.ullTotalPhys, m.ullAvailPhys, *total)
        }
        MeasureKind::SwapMemory { total } => {
            let m = memory();
            used_or_total(m.ullTotalPageFile, m.ullAvailPageFile, *total)
        }
        MeasureKind::Disk { drive, total } => {
            let (mut size, mut free) = (0u64, 0u64);
            let root = HSTRING::from(format!("{}\\", drive.trim_end_matches('\\')));
            let _ = unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut size), Some(&mut free)) };
            Value::number(if *total { size } else { free } as f64, size as f64)
        }
        MeasureKind::NetIn => net_speed(state, true),
        MeasureKind::NetOut => net_speed(state, false),
        MeasureKind::Uptime => Value::text(format_uptime(unsafe { GetTickCount64() } / 1000)),
        MeasureKind::Calc(expr) => Value::number(expr.eval(lookup), 1.0),
        MeasureKind::Text(text) => Value::text(text.clone()),
    }
}

fn used_or_total(total: u64, available: u64, want_total: bool) -> Value {
    let number = if want_total {
        total
    } else {
        total.saturating_sub(available)
    };
    Value::number(number as f64, total as f64)
}

fn cpu_percent(state: &mut State) -> f64 {
    let (mut idle, mut kernel, mut user) = Default::default();
    if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
        return 0.0;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // O tempo de kernel já inclui o ocioso.
    let now = (ticks(idle), ticks(kernel) + ticks(user));
    let Some(before) = state.cpu.replace(now) else {
        return 0.0;
    };
    let (idle, total) = (
        now.0.saturating_sub(before.0),
        now.1.saturating_sub(before.1),
    );
    if total == 0 {
        0.0
    } else {
        (1.0 - idle as f64 / total as f64).clamp(0.0, 1.0) * 100.0
    }
}

fn memory() -> MEMORYSTATUSEX {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    status
}

/// Bytes por segundo; o máximo é o pico já visto.
fn net_speed(state: &mut State, incoming: bool) -> Value {
    let (total, now) = (net_bytes(incoming), Instant::now());
    let speed = state
        .net
        .replace((total, now))
        .map_or(0.0, |(before, when)| {
            let seconds = now.duration_since(when).as_secs_f64().max(0.001);
            total.saturating_sub(before) as f64 / seconds
        });
    state.peak = state.peak.max(speed);
    Value::number(speed, state.peak.max(1.0))
}

fn net_bytes(incoming: bool) -> u64 {
    const HARDWARE_INTERFACE: u8 = 1;
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return 0;
        }
        let count = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts((&raw const (*table).Table).cast(), count);
        let sum = rows
            .iter()
            // Só placas físicas: filtros e adaptadores virtuais contariam em dobro.
            .filter(
                |row: &&windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2| {
                    row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE != 0
                },
            )
            .map(|row| {
                if incoming {
                    row.InOctets
                } else {
                    row.OutOctets
                }
            })
            .sum();
        FreeMibTable(table.cast());
        sum
    }
}

fn format_uptime(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    if days > 0 {
        format!("{days}d {hours}h {minutes:02}min")
    } else {
        format!("{hours}h {minutes:02}min")
    }
}

/// `strftime`, com nomes de dias e meses no idioma do Windows.
fn format_time(format: &str) -> String {
    let t = unsafe { GetLocalTime() };
    let name = |picture: &str| {
        let mut buffer = [0u16; 80];
        let length = unsafe {
            GetDateFormatEx(
                PCWSTR::null(),
                ENUM_DATE_FORMATS_FLAGS(0),
                Some(&t),
                &HSTRING::from(picture),
                Some(&mut buffer),
                None,
            )
        };
        String::from_utf16_lossy(&buffer[..(length - 1).max(0) as usize])
    };
    let hour12 = if t.wHour % 12 == 0 { 12 } else { t.wHour % 12 };

    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut code = chars.next();
        // `%#d`: sem o zero à esquerda.
        let bare = code == Some('#');
        if bare {
            code = chars.next();
        }
        let two = |n: u16| {
            if bare {
                n.to_string()
            } else {
                format!("{n:02}")
            }
        };
        match code {
            Some('H') => out += &two(t.wHour),
            Some('I') => out += &two(hour12),
            Some('M') => out += &two(t.wMinute),
            Some('S') => out += &two(t.wSecond),
            Some('p') => out += if t.wHour < 12 { "AM" } else { "PM" },
            Some('d') => out += &two(t.wDay),
            Some('m') => out += &two(t.wMonth),
            Some('y') => out += &two(t.wYear % 100),
            Some('Y') => out += &t.wYear.to_string(),
            Some('w') => out += &t.wDayOfWeek.to_string(),
            Some('a') => out += &name("ddd"),
            Some('A') => out += &name("dddd"),
            Some('b') => out += &name("MMM"),
            Some('B') => out += &name("MMMM"),
            Some('x') => out += &name("dd/MM/yyyy"),
            Some('X') => out += &format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond),
            Some('%') => out.push('%'),
            Some(other) => out.extend(['%', other]),
            None => out.push('%'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_codes() {
        assert_eq!(format_time("100%% %q %"), "100% %q %");
        let clock = format_time("%H:%M");
        assert!(clock.len() == 5 && clock.as_bytes()[2] == b':', "{clock}");
        assert!(format_time("%A").chars().count() > 3);
    }

    #[test]
    fn uptime() {
        assert_eq!(format_uptime(3_900), "1h 05min");
        assert_eq!(format_uptime(90_060), "1d 1h 01min");
    }

    #[test]
    fn reads_this_computer() {
        let measure = |name: &str, kind, invert| Measure {
            name: name.into(),
            kind,
            invert,
            min: None,
            max: None,
            substitute: Vec::new(),
        };
        let measures = [
            measure("ram", MeasureKind::PhysicalMemory { total: false }, false),
            measure(
                "free",
                MeasureKind::Disk {
                    drive: "C:".into(),
                    total: false,
                },
                false,
            ),
            measure(
                "used",
                MeasureKind::Disk {
                    drive: "C:".into(),
                    total: false,
                },
                true,
            ),
            measure(
                "calc",
                MeasureKind::Calc(core_win32::formula::parse("ram / 2 + later").unwrap()),
                false,
            ),
            measure("later", MeasureKind::NetIn, false),
        ];
        let mut states: Vec<State> = measures.iter().map(|_| State::default()).collect();
        let v = sample(&measures, &mut states);
        assert!(v[0].fraction() > 0.0 && v[0].fraction() < 1.0);
        assert_eq!(v[1].number + v[2].number, v[1].max);
        assert_eq!(v[3].number, v[0].number / 2.0);
    }
}
