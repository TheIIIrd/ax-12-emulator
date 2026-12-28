//! Debugger-only state. Register reads are side-effect free.
use super::*;
use ax12::{memory, Cpu};

const REGISTERS: [(&str, Option<u8>, &str); 18] = [
    (
        "W",
        None,
        "Рабочий регистр. Хранит операнд или результат команды. Отдельного адреса в памяти нет.",
    ),
    ("STATUS", Some(3), "Флаги процессора и выбор банка."),
    (
        "GPIO",
        Some(5),
        "Уровни GP5–GP0 при чтении портов. Аналоговые входы читаются как 0.",
    ),
    (
        "TRISIO",
        Some(0x85),
        "Направление GP5–GP0. 1 — вход, 0 — выход. GP3 работает только как вход или MCLR.",
    ),
    (
        "INTCON",
        Some(0x0b),
        "Разрешения и флаги прерываний. GIE — общее разрешение, PEIE — периферия.",
    ),
    (
        "PIR1",
        Some(0x0c),
        "Флаги событий периферии. Установленный флаг сам по себе не означает вход в обработчик.",
    ),
    (
        "TMR0",
        Some(1),
        "8-битный счётчик Timer0. При переполнении устанавливается T0IF в INTCON.",
    ),
    (
        "TMR1H",
        Some(0x0f),
        "Старший байт 16-битного счётчика Timer1.",
    ),
    (
        "TMR1L",
        Some(0x0e),
        "Младший байт 16-битного счётчика Timer1.",
    ),
    (
        "ANSEL",
        Some(0x9f),
        "ANS3–ANS0 выбирают аналоговые входы (1). ADCS задаёт тактирование АЦП.",
    ),
    (
        "CMCON",
        Some(0x19),
        "Управление компаратором. CM — режим, CIS — вход, CINV — инверсия, COUT — результат.",
    ),
    (
        "VRCON",
        Some(0x99),
        "Опорное напряжение компаратора. VREN — включение, VRR — диапазон, VR — ступень.",
    ),
    (
        "T1CON",
        Some(0x10),
        "Управление Timer1. TMR1ON включает таймер, TMR1CS выбирает источник тактов.",
    ),
    (
        "ADCON0",
        Some(0x1f),
        "Управление АЦП. ADON — включение, GO — преобразование, CHS — канал.",
    ),
    ("ADRESH", Some(0x1e), "Старший байт результата АЦП."),
    ("ADRESL", Some(0x9e), "Младший байт результата АЦП."),
    (
        "FSR",
        Some(memory::FSR),
        "Адрес для косвенного доступа через INDF. Банк задаёт сам адрес в FSR.",
    ),
    (
        "INDF",
        Some(0),
        "Результат чтения по адресу из FSR. У INDF нет собственной ячейки памяти.",
    ),
];

fn value(cpu: &Cpu, index: usize) -> u8 {
    REGISTERS[index]
        .1
        .map_or_else(|| cpu.w(), |addr| cpu.read(addr))
}

pub struct Snapshot {
    registers: [u8; REGISTERS.len()],
    ram: [u8; 64],
    stack: [u16; 8],
}
impl Snapshot {
    pub fn read(cpu: &Cpu) -> Self {
        Self {
            stack: *cpu.stack().0,
            registers: std::array::from_fn(|i| value(cpu, i)),
            ram: std::array::from_fn(|i| cpu.read(0x20 + i as u8)),
        }
    }
}

fn describe(cpu: &Cpu, index: usize, v: u8) -> String {
    let (name, addr, help) = REGISTERS[index];
    let address = addr.map_or_else(String::new, |a| format!(" · {a:02X}h"));
    let bit = |i: u8| (v >> i) & 1;
    let detail = match name {
        "STATUS" => format!(
            "RP0={} · банк памяти\n/TO={} · 0 после тайм-аута WDT\n/PD={} · 0 после SLEEP\nZ={} · нулевой результат\nDC={} · перенос из бита 3\nC={} · перенос, при вычитании 1 — без займа",
            bit(5), bit(4), bit(3), bit(2), bit(1), bit(0)
        ),
        "FSR" | "INDF" => {
            let ptr = cpu.read(memory::FSR);
            let target = memory::canonical(ptr);
            let data = cpu.read(0);
            match target {
                0 => format!("FSR = {ptr:02X}h. Чтение даёт 00h, запись игнорируется."),
                0x20..=0x5f => format!("FSR = {ptr:02X}h · RAM {target:02X}h = {data:02X}h"),
                _ => format!("FSR = {ptr:02X}h · INDF = {data:02X}h"),
            }
        }
        "GPIO" | "TRISIO" => format!("GP5…GP0    {:06b}", v & 63),
        "INTCON" => format!(
            "GIE={}   PEIE={}\nTimer0   T0IE={}   T0IF={}\nGP2/INT   INTE={}   INTF={}\nИзменение порта   GPIE={}   GPIF={}",
            bit(7), bit(6), bit(5), bit(2), bit(4), bit(1), bit(3), bit(0)
        ),
        "PIR1" => format!(
            "EEIF={} · EEPROM    ADIF={} · АЦП\nCMIF={} · компаратор    TMR1IF={} · Timer1",
            bit(7), bit(6), bit(3), bit(0)
        ),
        "TMR1H" | "TMR1L" => {
            let count = u16::from_be_bytes([cpu.read(15),cpu.read(14)]);
            format!("Timer1 · {count:04X}h · {count}")
        }
        "T1CON" => format!(
            "TMR1ON={}   TMR1CS={}   Делитель 1:{}",
            bit(0), bit(1), 1 << ((v >> 4) & 3)
        ),
        "ANSEL" => format!("ANS3…ANS0 = {:04b}   ADCS = {:03b}", v & 15, (v >> 4) & 7),
        "CMCON" | "VRCON" => {
            let fields = if name == "CMCON" {
                format!("CM={:03b}   CIS={}   CINV={}   COUT={}",v&7,bit(3),bit(4),bit(6))
            } else {
                format!("VREN={}   VRR={}   VR={}   COUT={}",bit(7),bit(5),v&15,(cpu.read(0x19)>>6)&1)
            };
            let reference = cpu.cvref_mv().map_or_else(||"CVREF выключена".into(),|mv|format!("CVREF · {mv:.2} мВ"));
            format!("{fields}\n{reference}")
        }
        "ADCON0" => format!(
            "ADON={}   GO={}   CHS=AN{}\nVCFG={}   ADFM={}",
            bit(0), bit(1), (v >> 2) & 3, bit(6), bit(7)
        ),
        "ADRESH" | "ADRESL" => {
            let code = cpu.adc_result();
            let ctrl = cpu.read(0x1f);
            let alignment = if ctrl & 128 == 0 { "влево" } else { "вправо" };
            let pending = if ctrl & 2 != 0 { "\nПреобразование ещё не завершено" } else { "" };
            format!("АЦП · {code} / 1023 · 0x{code:03X}\nВыравнивание по ADFM · {alignment}{pending}")
        }
        _ => String::new(),
    };
    format!("{name}{address}    {v:02X}h · {v} · {v:08b}\n{help}\n{detail}")
        .trim_end()
        .to_owned()
}

// Keep hints above the table so that adjacent values remain visible.
fn hint(ui: &Ui, response: &Response, text: impl FnOnce() -> String) {
    if !response.hovered() {
        return;
    }
    let mut tip = Tooltip::for_enabled(response);
    let mut anchor = response.interact_rect;
    anchor.min.y = ui.clip_rect().top().min(anchor.top());
    tip.popup = tip.popup.anchor(anchor).align(RectAlign::TOP_START);
    tip.show(|ui| {
        ui.set_max_width(320.);
        ui.label(text());
    });
}

fn changed(ui: &Ui, text: RichText) -> RichText {
    let c = palette(ui.ctx());
    text.color(c.warning)
        .background_color(c.selected)
        .underline()
}

fn byte(
    ui: &mut Ui,
    v: u8,
    old: Option<u8>,
    ink: Color32,
    location: impl FnOnce() -> String,
) -> Response {
    let text = RichText::new(format!("{v:02X}")).monospace().color(ink);
    if let Some(before) = old.filter(|old| *old != v) {
        let response = ui.label(changed(ui, text));
        hint(ui, &response, || {
            format!(
                "{}\nДо шага   {before:02X}h · {before:08b}\nПосле шага   {v:02X}h · {v:08b}",
                location()
            )
        });
        return response;
    }
    ui.label(text)
}

pub fn registers(ui: &mut Ui, cpu: &Cpu, previous: Option<&Snapshot>) {
    let c = palette(ui.ctx());
    let count = if ui.available_width() >= 410. { 3 } else { 2 };
    Grid::new(("registers", count))
        .num_columns(2 * count)
        .spacing([14., 4.])
        .show(ui, |ui| {
            for (i, (name, _, _)) in REGISTERS.iter().enumerate() {
                let v = value(cpu, i);
                let label = ui.label(RichText::new(*name).monospace().color(c.secondary));
                let old = previous.map(|s| s.registers[i]);
                let cell = byte(ui, v, old, c.accent, || name.to_string());
                let target = if old.is_some_and(|x| x != v) {
                    label
                } else {
                    label.union(cell)
                };
                hint(ui, &target, || describe(cpu, i, v));
                if i % count == count - 1 {
                    ui.end_row();
                }
            }
        });
}

fn ram_text(cpu: &Cpu) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for base in (0x20..0x60).step_by(16) {
        let _ = write!(text, "{base:02X}:");
        for addr in base..base + 16 {
            let _ = write!(text, " {:02X}", cpu.read(addr));
        }
        text.push('\n');
    }
    text
}

fn copy_ram(ui: &mut Ui, cpu: &Cpu) {
    let button = ui
        .add_sized([30., 26.], Button::new(""))
        .on_hover_text("Копировать RAM · 20h–5Fh в HEX по 16 байтов в строке");
    button.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, button.enabled(), "Копировать RAM")
    });
    let style = ui.style().interact(&button);
    for offset in [-2., 2.] {
        let center = button.rect.center() + vec2(offset, offset);
        ui.painter().rect(
            Rect::from_center_size(center, vec2(10., 12.)),
            2.,
            style.weak_bg_fill,
            style.fg_stroke,
            StrokeKind::Inside,
        );
    }
    if button.clicked() {
        ui.ctx().copy_text(ram_text(cpu));
    }
}

pub fn ram(ui: &mut Ui, cpu: &Cpu, previous: Option<&Snapshot>) {
    let c = palette(ui.ctx());
    let columns = if ui.available_width() >= 480. { 16 } else { 8 };
    Grid::new(("ram", columns))
        .min_col_width(0.)
        .spacing([8., 4.])
        .show(ui, |ui| {
            if columns == 16 {
                ui.label("");
                for col in 0..16 {
                    ui.add_sized(
                        [17., 18.],
                        Label::new(
                            RichText::new(format!("{col:X}"))
                                .monospace()
                                .color(c.secondary),
                        ),
                    );
                }
                copy_ram(ui, cpu);
                ui.end_row();
            }
            for base in (0x20..0x60).step_by(columns) {
                ui.label(
                    RichText::new(format!("{base:02X}"))
                        .monospace()
                        .color(c.accent),
                );
                for a in base..base + columns {
                    let v = cpu.read(a as u8);
                    let old = previous.map(|s| s.ram[a - 0x20]);
                    let response = byte(ui, v, old, c.text, || format!("RAM {a:02X}h"));
                    if old.is_none_or(|x| x == v) {
                        hint(ui, &response, || format!("RAM {a:02X}h · {v} · {v:08b}"));
                    }
                }
                if columns == 8 && base == 0x20 {
                    copy_ram(ui, cpu);
                }
                ui.end_row();
            }
        });
}

pub fn eeprom(ui: &mut Ui, cpu: &Cpu, running: bool) {
    let c = palette(ui.ctx());
    let width = ui.available_width();
    let narrow = width < 500.;
    let table_width = if narrow { width } else { width - 210. };
    let columns = if table_width >= 440. { 16 } else { 8 };
    let table = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        ui.spacing_mut().interact_size.y = 19.;
        let row = |ui: &mut Ui, address: &str, data: String, color| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(address).monospace().color(c.accent));
                ui.add_space(4.);
                ui.label(RichText::new(data).monospace().color(color));
            });
        };
        let header = (0..columns)
            .map(|i| format!(" {i:X}"))
            .collect::<Vec<_>>()
            .join(" ");
        row(ui, "  ", header, c.secondary);
        for (index, bytes) in cpu.eeprom().chunks_exact(columns).enumerate() {
            let data = bytes
                .iter()
                .map(|v| format!("{v:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            row(ui, &format!("{:02X}", index * columns), data, c.text);
        }
    };
    let status = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        ui.spacing_mut().interact_size.y = 18.;
        let registers = [
            ("Адрес", 0x9b, "EEADR (9Bh) · адрес ячейки"),
            ("Данные", 0x9a, "EEDATA (9Ah) · байт данных"),
            (
                "Управление",
                0x9c,
                "EECON1 (9Ch) · управление чтением и записью",
            ),
        ];
        if narrow {
            ui.horizontal_wrapped(|ui| {
                for (name, addr, hint) in registers {
                    ui.label(format!("{name} {:02X}", cpu.read(addr)))
                        .on_hover_text(hint);
                }
            });
        } else {
            for (name, addr, hint) in registers {
                ui.horizontal(|ui| {
                    ui.colored_label(c.secondary, name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.monospace(format!("{:02X}", cpu.read(addr)));
                    });
                })
                .response
                .on_hover_text(hint);
            }
        }
        let pending = cpu.pending_eeprom_write();
        let interrupted = cpu.read(0x9c) & 8 != 0;
        let completed = cpu.read(0x0c) & 0x80 != 0;
        if pending.is_some() || interrupted || completed {
            ui.separator();
        }
        if let Some((addr, byte, left)) = pending {
            ui.colored_label(c.accent, "Идёт запись");
            if !running {
                ui.monospace(format!("[{addr:02X}] = {byte:02X}"))
                    .on_hover_text("Адрес и байт зафиксированы при запуске записи. До завершения в таблице остаётся прежний байт.");
                ui.label(format!("Осталось {left} мкс"));
            }
        }
        if interrupted {
            ui.colored_label(c.warning, "WRERR · запись прервана");
        }
        if completed {
            ui.colored_label(c.success, "EEIF · запись завершена")
                .on_hover_text("Флаг остаётся установленным до очистки программой или сброса. Он может относиться к предыдущей записи.");
        }
    };
    let scroll = |id| {
        ScrollArea::vertical()
            .id_salt(id)
            .min_scrolled_height(0.)
            .auto_shrink([false, false])
    };
    if narrow {
        scroll("eeprom-compact").show(ui, |ui| {
            status(ui);
            ui.separator();
            table(ui);
        });
    } else {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(table_width);
                scroll("eeprom-data").show(ui, table);
            });
            ui.separator();
            ui.vertical(|ui| {
                scroll("eeprom-status").show(ui, status);
            });
        });
    }
}

pub fn stack(ui: &mut Ui, cpu: &Cpu, previous: Option<&Snapshot>) {
    let c = palette(ui.ctx());
    let (slots, next) = cpu.stack();
    ui.colored_label(c.secondary, format!("Следующая запись · ячейка {next}"))
        .on_hover_text("CALL и прерывания используют общий кольцевой стек. После возврата адрес остаётся в ячейке. Номер следующей записи не показывает глубину вызовов.");
    Grid::new("stack-slots").spacing([14., 4.]).show(ui, |ui| {
        for row in 0..4 {
            for i in [row, row + 4] {
                let ink = if i == next { c.accent } else { c.secondary };
                ui.label(RichText::new(format!("[{i}]")).monospace().color(ink));
                let v = slots[i];
                let text = RichText::new(format!("{v:04X}")).monospace();
                if let Some(old) = previous.map(|s| s.stack[i]).filter(|old| *old != v) {
                    let response = ui.label(changed(ui, text));
                    hint(ui, &response, || format!("Ячейка {i} · адрес возврата\nДо шага   {old:04X}h\nПосле шага   {v:04X}h"));
                } else {
                    ui.label(text.color(if i == next { c.accent } else { c.text }));
                }
            }
            ui.end_row();
        }
    });
}
