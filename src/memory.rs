pub const PCL: u8 = 2;
pub const STATUS: u8 = 3;
pub const FSR: u8 = 4;
pub const GPIO: u8 = 5;
pub const PCLATH: u8 = 10;
pub const INTCON: u8 = 11;
pub const TRISIO: u8 = 0x85;
pub const CMCON: u8 = 0x19;
pub const VRCON: u8 = 0x99;
pub const ANSEL: u8 = 0x9f;

// Absolute address after bank selection or FSR lookup.
pub fn canonical(a: u8) -> u8 {
    match a {
        0x80 | 0x82..=0x84 | 0x8a | 0x8b | 0xa0..=0xdf => a & 127,
        _ => a,
    }
}

pub fn power_on() -> [u8; 256] {
    let mut r = [0; 256];
    for (a, v) in [
        (STATUS, 0x18),
        (0x81, 0xff),
        (TRISIO, 0x3f),
        (0x90, 0x80),
        (0x95, 0x37),
        (ANSEL, 15),
    ] {
        r[a as usize] = v;
    }
    r
}

pub fn writable(a: u8) -> u8 {
    match a {
        1 | FSR | INTCON | 0x0e | 0x0f | 0x1e | 0x20..=0x5f | 0x81 | 0x9a | 0x9e => 0xff,
        STATUS => 0x27,
        GPIO | 0x95 => 0x37,
        TRISIO | 0x96 => 0x3f,
        PCLATH | CMCON => 0x1f,
        0x0c | 0x8c => 0xc9,
        0x10 | 0x9b | ANSEL => 0x7f,
        0x1f => 0xcf,
        0x8e => 3,
        0x90 => 0xfc,
        VRCON => 0xaf,
        0x9c => 0x0f,
        _ => 0,
    }
}
