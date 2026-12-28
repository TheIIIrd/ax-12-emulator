use super::*;
impl Drawing {
    pub(super) fn tracks(&self, j: Jumpers, debug: bool, changed: [bool; 2], hover: Option<usize>) {
        let c = self.c;
        let faint = c.secondary.lerp_to_gamma(c.bg, 0.46);
        let signal = |index| {
            if hover == Some(index) {
                c.accent
            } else {
                faint
            }
        };
        let data = if changed[0] { c.accent } else { signal(1) };
        let latch = if changed[1] { c.warning } else { signal(2) };
        // Separate tracks for shift clock, serial data and storage clock.
        self.trace(
            &[
                gp(4),
                (327., 460.),
                (316., 471.),
                (80., 471.),
                (66., 457.),
                (66., 162.),
                (78., 150.),
                (116., 150.),
            ],
            if changed[0] { data } else { signal(4) },
        );
        self.text(33., 254., "GP4", 12., c.secondary);
        self.text(33., 269., "CLK", 12., c.secondary);
        if j.led_data {
            self.trace(&[gp(1), (327., 355.), (321., 349.), (162., 349.)], data);
            self.trace(
                &[
                    (108., 349.),
                    (96., 349.),
                    (84., 337.),
                    (84., 212.),
                    (96., 200.),
                    (116., 200.),
                ],
                data,
            );
            if debug {
                self.arrow(84., 274., 0., -1., c.accent);
            }
        }
        if j.led_latch {
            self.p.rect_filled(self.area(327., 358., 5., 6.), 0., c.bg);
            self.trace(
                &[
                    gp(2),
                    (363., 369.),
                    (352., 358.),
                    (250., 358.),
                    (229., 379.),
                    (229., 429.),
                    (221., 437.),
                    (162., 437.),
                ],
                latch,
            );
            self.trace(
                &[
                    (108., 437.),
                    (87., 437.),
                    (75., 425.),
                    (75., 187.),
                    (87., 175.),
                    (116., 175.),
                ],
                latch,
            );
            if debug {
                self.arrow(75., 296., 0., -1., c.warning);
                self.arrow(279., 358., -1., 0., c.warning);
            }
        }
        if debug {
            self.arrow(66., 253., 0., -1., c.accent);
        }
        match j.display {
            Display::Led => {
                // Only the exposed track between the pin and the bus is available.
                let bus = 112.;
                let pin = 134. - LEAD_LENGTH;
                self.trace(&[(250., 134.), (250., bus)], latch);
                self.trace(&[(174., bus), (363., bus)], latch);
                if debug {
                    self.arrow(250., (bus + TRACK_WIDTH / 2. + pin) / 2., 0., -1., c.accent);
                }
            }
            Display::Seven => {
                let pin = 278. + LEAD_LENGTH;
                let display = 314.;
                self.trace(&[(278., 175.), (display, 175.)], latch);
                if debug {
                    self.arrow((pin + display) / 2., 175., 1., 0., c.accent);
                }
            }
            Display::Off => {}
        }

        self.trace(
            &[
                gp(3),
                (363., 459.),
                (344., 478.),
                (313., 478.),
                (307., 484.),
                (307., 490.),
            ],
            signal(3),
        );
        if j.s3 {
            // Leave a gap in CLK where the S3 track crosses it.
            self.p.rect_filled(self.area(291., 471., 6., 5.), 0., c.bg);
            self.trace(
                &[
                    gp(5),
                    (291., 476.),
                    (286., 481.),
                    (223., 481.),
                    (197., 507.),
                    (162., 507.),
                ],
                signal(5),
            );
            self.trace(
                &[
                    (108., 507.),
                    (98., 507.),
                    (88., 517.),
                    (88., 532.),
                    (100., 544.),
                    (244., 544.),
                    (252., 536.),
                    (252., 528.),
                ],
                signal(5),
            );
        }
    }
    pub(super) fn serial(&self, j: Jumpers, sync: bool, debug: bool) {
        let ready = !sync || j.has_uart_pair();
        let tx = if ready { self.c.accent } else { self.c.muted };
        let rx = if ready {
            self.c.secondary
        } else {
            self.c.muted
        };
        if !j.s3 {
            self.trace(
                &[
                    gp(5),
                    (291., 462.),
                    (281., 472.),
                    (226., 472.),
                    (213., 485.),
                    (162., 485.),
                ],
                rx,
            );
            self.trace(
                &[
                    (108., 485.),
                    (87., 485.),
                    (75., 473.),
                    (75., 142.),
                    (110., 107.),
                    (110., 55.),
                    (122., 43.),
                    (221., 43.),
                    (228., 36.),
                    (228., 32.),
                ],
                rx,
            );
            if debug && ready {
                self.arrow(75., 309., 0., 1., rx);
                if sync {
                    self.arrow(75., 245., 0., -1., rx);
                }
            }
        }
        if !j.led_data {
            self.trace(
                &[
                    gp(1),
                    (327., 357.),
                    (319., 349.),
                    (264., 349.),
                    (242., 371.),
                    (162., 371.),
                ],
                tx,
            );
            self.trace(
                &[
                    (108., 371.),
                    (96., 371.),
                    (84., 359.),
                    (84., 146.),
                    (119., 111.),
                    (119., 59.),
                    (126., 52.),
                    (280., 52.),
                    (290., 42.),
                    (290., 32.),
                ],
                tx,
            );
            if debug && ready {
                self.arrow(84., 277., 0., -1., tx);
            }
        }
    }
}
