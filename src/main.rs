mod console;
use ax12::{
    disassemble,
    firmware::{parse, read_limited, MAX_BYTES},
};
use std::{ffi::OsString, io::Write, path::PathBuf, process::ExitCode};

const HELP:&str="ax12 FILE.hex [--cpu-steps N [--inputs-mv GP0 GP1] | --board | --wav СЕКУНДЫ ФАЙЛ.wav | --vcd МКС ФАЙЛ.vcd]\nБез параметров выводит дизассемблер. N от 1 до 10000.\n--cpu-steps — трасса PIC без платы. --inputs-mv задаёт два напряжения от 0 до 5000 мВ.\n--board — интерактивная плата.\n--vcd — сигналы GP0–GP5 с начала работы, от 1 до 10000 мкс.\n--wav — звук GP0, от 0,001 до 60 секунд. WAV и VCD сохраняются только в новый файл.";

enum Mode {
    Disassemble,
    Board,
    Trace {
        limit: usize,
        inputs: Option<(u16, u16)>,
    },
    Wav(u32, PathBuf),
    Vcd(u32, PathBuf),
}

fn parse_mode(args: &[OsString]) -> Result<Mode, String> {
    match args {
        [] => Ok(Mode::Disassemble),
        [flag] if flag == "--board" => Ok(Mode::Board),
        [flag, duration, path] if flag == "--vcd" => {
            let us = duration.to_str().and_then(|v| v.parse().ok()).ok_or(HELP)?;
            ax12::capture::validate_path(path.as_ref())?;
            Ok(Mode::Vcd(us, path.into()))
        }
        [flag, duration, path] if flag == "--wav" => {
            let us = ax12::wav::duration_us(duration.to_str().ok_or(HELP)?)?;
            ax12::wav::validate_path(path.as_ref())?;
            Ok(Mode::Wav(us, path.into()))
        }
        [flag, count, rest @ ..] if flag == "--cpu-steps" => {
            let limit = count
                .to_str()
                .and_then(|v| v.parse().ok())
                .filter(|v| (1..=10000).contains(v))
                .ok_or(HELP)?;
            let mv = |v: &OsString| v.to_str().and_then(|s| s.parse::<u16>().ok()).ok_or(HELP);
            let inputs = match rest {
                [] => None,
                [key, a, b] if key == "--inputs-mv" => Some((mv(a)?, mv(b)?)),
                _ => return Err(HELP.into()),
            };
            Ok(Mode::Trace { limit, inputs })
        }
        _ => Err(HELP.into()),
    }
}

fn inspect(out: &mut impl Write) -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next() else {
        writeln!(out, "{HELP}")?;
        return Ok(());
    };
    if path == "--help" || path == "-h" {
        writeln!(out, "{HELP}")?;
        return Ok(());
    }
    let mode = parse_mode(&args.collect::<Vec<_>>())?;
    let data = read_limited(std::path::Path::new(&path), MAX_BYTES)
        .map_err(|e| format!("{path:?}: {e}"))?;
    let image = parse(&data).map_err(|e| format!("{path:?}: {e}"))?;
    let config = image
        .config
        .map_or_else(|| "нет".into(), |w| format!("0x{w:04X}"));
    writeln!(
        out,
        "PIC12F675   CONFIG: {config}   EEPROM: {} байт",
        image.eeprom.iter().flatten().count()
    )?;
    match mode {
        Mode::Vcd(us, path) => {
            let trace = ax12::capture::Capture::record(ax12::board::Board::new(&image)?, us)?;
            ax12::capture::save_new(&path, &trace.vcd()?)?;
            writeln!(out, "VCD · GP0–GP5 · {us} мкс · {}", path.display())?;
        }
        Mode::Wav(us, path) => {
            let bytes = ax12::wav::render(ax12::board::Board::new(&image)?, us, |_| true)?;
            ax12::wav::save_new(&path, &bytes)?;
            writeln!(
                out,
                "WAV · {} отсчётов · 48 кГц · {}",
                (bytes.len() - 44) / 2,
                path.display()
            )?;
        }
        Mode::Board => return console::session(&image, out),
        Mode::Disassemble => {
            writeln!(out, "Адрес Слово  Команда")?;
            for (i, w) in image.flash.iter().enumerate() {
                if let Some(word) = w {
                    writeln!(out, "{i:04X}  {word:04X}   {}", disassemble(*word))?
                }
            }
        }
        Mode::Trace { limit, inputs } => {
            writeln!(out,"Трасса PIC без платы. CONFIG игнорируется, EEPROM без начального образа, WDT выключен.")?;
            let mut cpu = image.cpu_only().map_err(|e| e.to_string())?;
            if let Some((a, b)) = inputs {
                cpu.set_inputs_mv(0, Some(a), Some(b))?;
                writeln!(out, "GP0 = {a} мВ · GP1 = {b} мВ")?;
            }
            writeln!(
                out,
                " PC   WORD   INSTRUCTION        W  STATUS  GPIO  CYCLES"
            )?;
            for _ in 0..limit {
                let s = cpu.step().map_err(|e| e.at(cpu.pc()))?;
                if let Some(note) = image.fetch_note(s.pc) {
                    writeln!(out, "[{note}]")?;
                }
                if s.interrupt_entry {
                    writeln!(out, "IRQ -> 0004")?;
                }
                writeln!(
                    out,
                    "{:04X}  {:04X}   {:18} {:02X}    {:02X}     {:02X}    {}",
                    s.pc,
                    s.word,
                    disassemble(s.word),
                    cpu.w(),
                    cpu.status(),
                    cpu.output_latch(),
                    cpu.cycles()
                )?;
                if cpu.sleeping() {
                    writeln!(out, "SLEEP")?;
                    break;
                }
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match inspect(&mut std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
