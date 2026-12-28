//! Strict byte-addressed Intel HEX reader for PIC12F675.
use crate::{Cpu, WORDS};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::Path,
};
pub const MAX_BYTES: usize = 1024 * 1024;

/// Check the declared size and bound the read even if the file grows.
pub fn read_limited(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    let meta = path.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("Выберите обычный файл"));
    }
    let too_large = || io::Error::other(format!("Файл больше {} КиБ", max / 1024));
    if meta.len() > max as u64 {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take((max as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(too_large());
    }
    Ok(bytes)
}
#[derive(Debug)]
pub struct Image {
    pub flash: [Option<u16>; WORDS],
    pub config: Option<u16>,
    pub ids: [Option<u16>; 4],
    pub eeprom: [Option<u8>; 128],
}

impl Image {
    fn program_word(&self, index: usize) -> u16 {
        self.flash[index].unwrap_or(if index == WORDS - 1 { 0x3480 } else { 0x3fff })
    }

    /// Explain an implicit instruction or an explicitly erased calibration slot.
    pub fn fetch_note(&self, pc: u16) -> Option<String> {
        let index = usize::from(pc) & (WORDS - 1);
        let source = match self.flash[index] {
            None if index == WORDS - 1 => "виртуальная калибровка",
            None => "адрес отсутствует в HEX",
            Some(0x3fff) if index == WORDS - 1 => "в HEX записано 3FFF вместо RETLW",
            _ => return None,
        };
        let op = crate::disassemble(self.program_word(index));
        Some(format!("Flash {index:04X} · {op} · {source}"))
    }

    pub fn configured_cpu(&self) -> Result<Cpu, String> {
        let config = self.config.unwrap_or(0x3ff4);
        if config & 7 != 4 {
            return Err(format!("CONFIG 0x{config:04X} · для эмуляции PIC12F675 выберите _INTRC_OSC_NOCLKOUT (4 МГц)"));
        }
        let mut cpu = self.cpu_only().map_err(|e| e.to_string())?;
        cpu.mclr = config & 32 != 0;
        cpu.wdt = (config & 8 != 0).then(Default::default);
        cpu.ee = self.eeprom.map(|v| v.unwrap_or(255));
        Ok(cpu)
    }
    /// Only loads instruction words. Fuse and EEPROM behaviour belongs to the board.
    pub fn cpu_only(&self) -> Result<Cpu, crate::Error> {
        let words: [u16; WORDS] = std::array::from_fn(|i| self.program_word(i));
        Cpu::new(&words)
    }
}

fn nibble(x: u8) -> Option<u8> {
    match x {
        b'0'..=b'9' => Some(x - b'0'),
        b'A'..=b'F' => Some(x - b'A' + 10),
        b'a'..=b'f' => Some(x - b'a' + 10),
        _ => None,
    }
}

fn record(line: &[u8]) -> Result<Vec<u8>, &'static str> {
    if !(11..=521).contains(&line.len()) || line[0] != b':' || line.len() & 1 == 0 {
        return Err("неверный формат записи");
    }
    let mut bytes = Vec::with_capacity(line.len() / 2);
    for pair in line[1..].as_chunks::<2>().0 {
        let hi = nibble(pair[0]).ok_or("неверная цифра HEX")?;
        let lo = nibble(pair[1]).ok_or("неверная цифра HEX")?;
        bytes.push(hi * 16 + lo);
    }
    if bytes.len() != usize::from(bytes[0]) + 5 {
        return Err("неверная длина данных");
    }
    if bytes.iter().copied().fold(0u8, u8::wrapping_add) != 0 {
        return Err("неверная контрольная сумма");
    }
    Ok(bytes)
}

pub fn parse(input: &[u8]) -> Result<Image, String> {
    if input.len() > MAX_BYTES {
        return Err("HEX превышает 1 МиБ".into());
    }
    if input.starts_with(b"\xff\xfe") || input.starts_with(b"\xfe\xff") {
        return Err("Обнаружена метка UTF-16. Сохраните HEX в ASCII или UTF-8.".into());
    }
    let input = input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input);
    let mut base = 0u32;
    let mut eof = false;
    let mut map = BTreeMap::new();
    // Count CRLF once, including when a file mixes line endings.
    let lines = input.split(|&v| v == b'\n').flat_map(|raw| {
        raw.strip_suffix(b"\r")
            .unwrap_or(raw)
            .split(|&v| v == b'\r')
    });
    for (i, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        let n = i + 1;
        if eof {
            return Err(format!("Строка {n}: данные после EOF"));
        }
        let r = record(line).map_err(|e| format!("Строка {n}: {e}"))?;
        let offset = u32::from(u16::from_be_bytes([r[1], r[2]]));
        let data = &r[4..r.len() - 1];
        match r[3] {
            0 => {
                if offset + data.len() as u32 > 65536 {
                    return Err(format!("Строка {n}: переход границы блока"));
                }
                for (j, &v) in data.iter().enumerate() {
                    let a = base
                        .checked_add(offset + j as u32)
                        .ok_or_else(|| format!("Строка {n}: переполнение адреса"))?;
                    if !matches!(a,0..=0x7ff|0x4000..=0x4007|0x400e..=0x400f|0x4200..=0x42ff) {
                        return Err(format!("Строка {n}: байт 0x{a:X} вне карты PIC12F675"));
                    }
                    if let Some((_, first)) = map.insert(a, (v, n)) {
                        return Err(format!(
                            "Строка {n}: байт 0x{a:X} уже задан в строке {first}"
                        ));
                    }
                }
            }
            1 if offset == 0 && data.is_empty() => eof = true,
            2 | 4 if offset == 0 && data.len() == 2 => {
                base = u32::from(u16::from_be_bytes([data[0], data[1]]))
                    << if r[3] == 2 { 4 } else { 16 };
            }
            ty => return Err(format!("Строка {n}: недопустимая запись типа {ty:02X}")),
        }
    }
    if !eof {
        return Err("Нет EOF".into());
    }
    let mut image = Image {
        flash: [None; WORDS],
        ids: [None; 4],
        config: None,
        eeprom: [None; 128],
    };
    for (&a, &(v, n)) in &map {
        let Some(&(other, _)) = map.get(&(a ^ 1)) else {
            return Err(format!("Строка {n}: неполное слово у байта 0x{a:X}"));
        };
        if a & 1 != 0 {
            continue;
        }
        let w = u16::from_le_bytes([v, other]);
        let addr = (a / 2) as usize;
        if w > 0x3fff {
            return Err(format!("Строка {n}: слово 0x{addr:X} шире 14 бит"));
        }
        match addr {
            0..=0x3ff => image.flash[addr] = Some(w),
            0x2000..=0x2003 => image.ids[addr - 0x2000] = Some(w),
            0x2007 => image.config = Some(w),
            0x2100..=0x217f if other == 0 => image.eeprom[addr - 0x2100] = Some(v),
            _ => return Err(format!("Строка {n}: неверное слово EEPROM 0x{addr:X}")),
        }
    }
    if image.flash.iter().all(Option::is_none) {
        return Err("Нет программы во Flash".into());
    }
    Ok(image)
}
