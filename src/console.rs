use ax12::{
    board::{Board, Button, Display, Gp0},
    firmware::Image,
    memory::GPIO,
};
use std::{
    io::{self, BufRead, Write},
    sync::mpsc::{self, RecvTimeoutError},
    time::{Duration, Instant},
};

const HELP: &str = "run | pause | step [1..1000000] | show | ram | reset | quit
tap s1/s2/s3 | down s1/s2/s3 | up s1/s2/s3
jp1 s1/piezo/ain | jp2 data/txd | jp3 latch/1wire | jp4 s3/rxd | jp5 led/7seg/off
uart | uart clear | baud 9600 | send 41 58
vr1 0..5000 (мВ) | Без устройства: 1wire. Сигнал PIEZO измеряется без воспроизведения.";

fn show(out: &mut impl Write, b: &Board, image: &Image, live: bool) -> io::Result<()> {
    let cpu = b.cpu();
    let mode = if b.reset_held() {
        "MCLR"
    } else if cpu.sleeping() {
        if live {
            "SLEEP"
        } else {
            "PAUSE/SLEEP"
        }
    } else if live {
        "RUN"
    } else {
        "PAUSE"
    };
    let jp = b.jumpers();
    write!(
        out,
        "{mode}  {} us  PC={:04X} GPIO={:02X}  ",
        cpu.cycles(),
        cpu.next_pc(),
        cpu.read(GPIO)
    )?;
    if !cpu.sleeping() && !b.reset_held() {
        if let Some(note) = image.fetch_note(cpu.next_pc()) {
            write!(out, "[{note}]  ")?;
        }
    }
    match jp.display {
        Display::Led => write!(out, "LED={}", b.latched().binary())?,
        Display::Seven => write!(
            out,
            "7SEG={}  dp..a={}",
            b.latched().digit().unwrap_or('-'),
            b.latched().binary()
        )?,
        Display::Off => write!(out, "OFF")?,
    }
    if let Some(w) = cpu.watchdog() {
        write!(
            out,
            "  WDT={}ms RESETS={} WAKES={}",
            w.period_ms, w.resets, w.wakeups
        )?;
    }
    if jp.gp0 == Gp0::Ain {
        write!(
            out,
            "  VR1={} mV  ADRESH:ADRESL={:02X}:{:02X}",
            b.vr1_mv(),
            cpu.read(0x1e),
            cpu.read(0x9e)
        )?;
    }
    let cm = cpu.read(ax12::memory::CMCON);
    if !matches!(cm & 7, 0 | 7) {
        write!(out, "  CMCON={cm:02X} COUT={}", (cm >> 6) & 1)?;
        if let Some(mv) = cpu.cvref_mv() {
            write!(out, " CVREF={mv:.2} mV")?;
        }
    }
    if jp.gp0 == Gp0::Piezo {
        if let Some(hz) = b.tone_hz() {
            write!(out, "  PIEZO={hz:.2} Hz")?
        } else {
            write!(out, "  PIEZO=—")?
        }
    }
    if !jp.led_data || !jp.s3 {
        let u = b.uart();
        write!(
            out,
            "  UART={} TX=[{}] RX_PENDING={} ERR={} LOST={} RX_CANCELLED={}",
            u.baud(),
            u.render(true, 16),
            u.pending(),
            u.errors(),
            u.lost(),
            u.rx_cancelled()
        )?;
    }
    if b.conflicts() != 0 {
        write!(out, "  CONFLICT={:02X}", b.conflicts())?
    }
    if b.floating() != 0 {
        write!(out, "  FLOAT={:02X}", b.floating())?
    }
    writeln!(
        out,
        "  [{:?} {} {} {} {:?}]",
        jp.gp0,
        if jp.led_data { "DATA" } else { "TxD" },
        if jp.led_latch { "LATCH" } else { "1Wire*" },
        if jp.s3 { "S3" } else { "RxD" },
        jp.display
    )
}

fn action(b: &mut Board, args: &[&str], live: &mut bool) -> Result<(), String> {
    let mut j = b.jumpers();
    let mut steps = 0;
    match args {
        ["uart", "clear"] => b.clear_uart(),
        ["baud", n] => b.set_baud(n.parse().map_err(|_| "Неверная скорость UART")?)?,
        ["send", bytes @ ..] => b.send_uart(&ax12::uart::parse_bytes(&bytes.join(" "), true)?)?,
        ["run"] => *live = true,
        ["pause"] => *live = false,
        ["reset"] => b.reset(),
        ["show"] | [] => (),
        ["step"] => {
            *live = false;
            steps = 1
        }
        ["step", n] => {
            steps = n
                .parse::<u32>()
                .ok()
                .filter(|v| (1..=1_000_000).contains(v))
                .ok_or("Количество шагов от 1 до 1000000")?;
            *live = false;
        }
        ["jp1", "s1"] => j.gp0 = Gp0::S1,
        ["jp1", "piezo"] => j.gp0 = Gp0::Piezo,
        ["vr1", mv] => b.set_vr1_mv(
            mv.parse::<u16>()
                .ok()
                .filter(|v| *v <= 5000)
                .ok_or("VR1 от 0 до 5000 мВ")?,
        ),
        ["jp1", "ain"] => j.gp0 = Gp0::Ain,
        ["jp2", "data"] => j.led_data = true,
        ["jp2", "txd"] => j.led_data = false,
        ["jp3", "latch"] => j.led_latch = true,
        ["jp3", "1wire"] => j.led_latch = false,
        ["jp4", "s3"] => j.s3 = true,
        ["jp4", "rxd"] => j.s3 = false,
        ["jp5", "led"] => j.display = Display::Led,
        ["jp5", "7seg"] => j.display = Display::Seven,
        ["jp5", "off"] => j.display = Display::Off,
        [cmd @ ("tap" | "down" | "up"), s] => {
            let button = match *s {
                "s1" => Button::S1,
                "s2" => Button::S2,
                "s3" => Button::S3,
                _ => return Err("Нужна кнопка S1, S2 или S3".into()),
            };
            b.set_button(button, *cmd != "up");
            if *cmd == "tap" {
                let result = if b.reset_held() {
                    Ok(())
                } else {
                    advance(b, 60)
                };
                b.set_button(button, false);
                result?;
                steps = 150;
            }
        }
        _ => return Err("Неизвестная команда. Справка — help".into()),
    }
    if j != b.jumpers() {
        b.configure(j)
    }
    advance(b, steps)
}
fn advance(b: &mut Board, n: u32) -> Result<(), String> {
    for _ in 0..n {
        b.advance().map_err(|e| e.at(b.cpu().pc()))?;
    }
    Ok(())
}

pub fn session(image: &Image, out: &mut impl Write) -> Result<(), Box<dyn std::error::Error>> {
    let mut b = Board::new(image)?;
    if image.config.is_none() {
        writeln!(out, "Нет CONFIG. Принято INTRC 4 МГц, MCLR ON, WDT OFF.")?
    }
    let (tx, rx) = mpsc::sync_channel(16);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut live = false;
    writeln!(out, "{HELP}")?;
    show(out, &b, image, live)?;
    out.flush()?;
    let mut start = Instant::now();
    let mut base = b.cpu().cycles();
    loop {
        let event = if live && !b.reset_held() {
            rx.recv_timeout(Duration::from_millis(2))
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        if live && !b.reset_held() {
            let target = base + start.elapsed().as_micros() as u64;
            let end = target.min(b.cpu().cycles() + 10_000);
            while b.cpu().cycles() < end {
                if let Err(e) = b.advance() {
                    live = false;
                    writeln!(out, "Пауза · {}", e.at(b.cpu().pc()))?;
                    show(out, &b, image, live)?;
                    out.flush()?;
                    break;
                }
            }
        }
        let line = match event {
            Ok(s) => s.to_ascii_lowercase(),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let args: Vec<_> = line.split_whitespace().collect();
        match args.as_slice() {
            ["quit" | "exit"] => break,
            ["ram"] => {
                for base in (0x20..0x60).step_by(16) {
                    write!(out, "RAM {base:02X}:")?;
                    for addr in base..base + 16 {
                        write!(out, " {:02X}", b.cpu().read(addr))?;
                    }
                    writeln!(out)?;
                }
            }
            ["uart"] => writeln!(
                out,
                "TxD · {}\nHEX · {}",
                b.uart().render(false, 512),
                b.uart().render(true, 512)
            )?,
            ["help"] => writeln!(out, "{HELP}")?,
            _ => {
                if let Err(e) = action(&mut b, &args, &mut live) {
                    writeln!(out, "Ошибка: {e}")?
                }
            }
        }
        show(out, &b, image, live)?;
        out.flush()?;
        base = b.cpu().cycles();
        start = Instant::now();
    }
    Ok(())
}
