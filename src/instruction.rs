// DS41190G, Table 10-2. Keep aliases, reject reserved encodings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Nop,
    Return,
    Retfie,
    Sleep,
    Clrwdt,
    Movwf,
    Clrw,
    Clrf,
    Subwf,
    Decf,
    Iorwf,
    Andwf,
    Xorwf,
    Addwf,
    Movf,
    Comf,
    Incf,
    Decfsz,
    Rrf,
    Rlf,
    Swapf,
    Incfsz,
    Bcf,
    Bsf,
    Btfsc,
    Btfss,
    Call,
    Goto,
    Movlw,
    Retlw,
    Iorlw,
    Andlw,
    Xorlw,
    Sublw,
    Addlw,
}

pub fn decode(word: u16) -> Option<Op> {
    use Op::*;
    Some(match word {
        0 | 0x20 | 0x40 | 0x60 => Nop,
        8 => Return,
        9 => Retfie,
        0x63 => Sleep,
        0x64 => Clrwdt,
        0x80..=0xff => Movwf,
        0x100..=0x17f => Clrw,
        0x180..=0x1ff => Clrf,
        0x200..=0xfff => [
            Subwf, Decf, Iorwf, Andwf, Xorwf, Addwf, Movf, Comf, Incf, Decfsz, Rrf, Rlf, Swapf,
            Incfsz,
        ][(word >> 8) as usize - 2],
        0x1000..=0x1fff => [Bcf, Bsf, Btfsc, Btfss][((word >> 10) & 3) as usize],
        0x2000..=0x27ff => Call,
        0x2800..=0x2fff => Goto,
        0x3000..=0x33ff => Movlw,
        0x3400..=0x37ff => Retlw,
        0x3800..=0x38ff => Iorlw,
        0x3900..=0x39ff => Andlw,
        0x3a00..=0x3aff => Xorlw,
        0x3c00..=0x3dff => Sublw,
        0x3e00..=0x3fff => Addlw,
        _ => return None,
    })
}

/// Format encoded operands without guessing RP0 or PCLATH.
pub fn disassemble(word: u16) -> String {
    use Op::*;
    let Some(op) = decode(word) else {
        return format!("DW 0x{word:04X}");
    };
    let name = format!("{op:?}").to_ascii_uppercase();
    let f = word & 127;
    match op {
        Nop | Return | Retfie | Sleep | Clrwdt | Clrw => name,
        Movwf | Clrf => format!("{name} 0x{f:02X}"),
        Call | Goto => format!("{name} 0x{:04X}", word & 0x7ff),
        Movlw | Retlw | Addlw | Sublw | Xorlw | Andlw | Iorlw => {
            format!("{name} 0x{:02X}", word & 255)
        }
        Bcf | Bsf | Btfsc | Btfss => format!("{name} 0x{f:02X}, {}", (word >> 7) & 7),
        _ => format!(
            "{name} 0x{f:02X}, {}",
            if word & 128 == 0 { "W" } else { "F" }
        ),
    }
}
