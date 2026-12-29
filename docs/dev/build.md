# Как собрать AX-12

[Первый запуск](../../README.md) · [План выпуска](../../PLAN.md)

Все команды выполняйте из папки с Cargo.toml. Используйте Rust и Cargo. В Cargo.toml указан минимум Rust 1.88. Для повторения сборки GitHub Actions используйте Rust 1.90.0. При первой сборке нужен доступ к зависимостям. GPASM из gputils требуется для сборки ASM. Готовые HEX работают без него.

## NixOS

При установленном Rust выполните одну команду.

~~~sh
nix-shell ./ax12-local.nix --run ax12
~~~

Конфигурация берёт cargo и rustc из PATH, поэтому не добавляйте --pure. Настройки, кэш Cargo и сборки сохраняются в .ax12 внутри проекта. Для запуска без GPASM используйте `nix-shell ./ax12-local.nix --arg withGpasm false --run ax12`.

Если Rust не установлен, войдите в окружение из shell.nix и запустите программу.

~~~sh
nix-shell --run 'cargo run --locked --release --features audio,serial --bin ax12-gui'
~~~

## Windows, Linux и macOS

- Windows — инструменты сборки C++ для MSVC и Windows SDK.
- Linux — компоновщик, pkg-config и заголовки ALSA. Для запуска нужны X11 или Wayland и OpenGL.
- macOS — инструменты командной строки Xcode.

~~~sh
cargo build --locked --release --features audio,serial --bin ax12-gui
~~~

Результат находится в target/release, в Windows это ax12-gui.exe. Для запуска из исходников замените build на run. Для графики без COM и звука замените audio,serial на gui.

## Консоль

~~~sh
cargo run --locked -- examples/led_pattern.hex --cpu-steps 120
~~~

Без параметров после HEX выводится дизассемблер. Вместо --cpu-steps 120 используйте --board для интерактивного режима, --wav 2 new.wav для двух секунд звука GP0 или --vcd 100 new.vcd для 100 мкс сигналов. Выберите новое имя файла. Для графического приложения используйте команду с --bin ax12-gui.

## Проверки

Для обычной проверки выполните две команды. Для первой нужен компонент rustfmt.

~~~sh
cargo fmt --check
cargo test --locked --all-features
~~~

Для полного прогона в отладочной сборке замените вторую команду следующей. Потребуются GPASM с заголовками PIC и доступный аудиовыход. В Linux подойдёт виртуальный выход ALSA.

~~~sh
cargo test --locked --all-features -- --include-ignored
~~~

[Замер T17](timing.md) выполняйте отдельно в release. [Карта тестов](coverage.md) поможет выбрать нужный сценарий.

## Упаковка

[GitHub Actions](github.md) собирает GUI для каждой системы. Для локальной упаковки сначала соберите GUI со всеми функциями. Ниже пример для Linux x64. Для другой системы возьмите значение `host` из `rustc -vV`. В Windows замените `python3` на `python`.

~~~sh
cargo fetch --locked --target x86_64-unknown-linux-gnu
cargo build --locked --release --all-features --bin ax12-gui
python3 tools/package_gui.py x86_64-unknown-linux-gnu
~~~

В `dist` появится ZIP с программой, инструкциями, примерами, лицензиями и контрольной суммой. Скрипт проверяет содержимое архива и сверяет встроенные прошивки со связанными HEX. Запуск проверяйте [отдельно](../checks/start.md).

Для дополнительной проверки локальной сборки **Windows x64 GNU** используйте `python tools/check_windows.py ПУТЬ_К_ZIP ПУТЬ_К_EXE`. Укажите исходный EXE той же сборки. Скрипт рассчитан на зависимости MinGW. Для архивов MSVC из GitHub Actions используйте общую проверку упаковщика.

## Перед выпуском

Проверьте шаг **Audit locked dependencies** в задании Linux x64. Для повторения вручную выполните `cargo audit --file Cargo.lock` из корня проекта с установленным cargo-audit. Нужен доступ к свежей базе RustSec.

**29 декабря 2026 года, alpha.13.** cargo-audit 0.23.0 проверил 337 записей Cargo.lock по [базе RustSec](https://github.com/RustSec/advisory-db/commit/488409539a41dad06af92ce9b896740d80d25e19). Совпадений с известными уязвимостями нет. Осталось одно предупреждение — [поддержка ttf-parser прекращена](https://rustsec.org/advisories/RUSTSEC-2026-0192.html).

Версия 0.25.1 нужна для отрисовки текста через egui. AX-12 использует встроенные шрифты. При следующем обновлении egui проверьте цепочку командой `cargo tree --locked --all-features -i ttf-parser`, а затем проверьте кириллицу в окне приложения.
