# Сверка PIC12F675 в Proteus

[Приёмка](start.md) · [Ограничения модели](../reference/pic.md)

Это отдельная проверка ядра. Она не требует COM. Для обмена используйте [петлю А](../labs/compim.md) или [стенд Б](../../proteus/README.md).

## В. Цифровые проверки

1. Создайте схему в Proteus 8. Добавьте PIC12F675 (U1), источник VDC на 5 В и терминал GROUND. Подключите плюс к VDD (1) и GP3/MCLR (4), минус к VSS (8) и земле. Для скрытых VDD и VSS проверьте Design → Configure Power Rails.
2. Установите Clock Frequency 4 MHz. Используйте конфигурацию из HEX. В Program File выберите файл из папки tests/fixtures.
3. Нажмите Run, затем Pause после 2 мс модельного времени. Для WDT и EEPROM подождите не менее 100 мс. Откройте Debug → PIC CPU Data Memory для U1. Если метки готовности нет, возобновите выполнение и проверьте ещё раз.
4. Сохраните снимок с именем прошивки. Для следующего опыта остановите симуляцию, замените Program File и начните с начала.

| Файл | Что записать | Контроль |
|---|---|---|
| [timer0_latency.hex](../../tests/fixtures/timer0_latency.hex) | 20h–25h | 23h = A5 |
| [digital_checks.hex](../../tests/fixtures/digital_checks.hex) | 20h–2Eh | 2Eh = A5 |
| [watchdog_modes.hex](../../tests/fixtures/watchdog_modes.hex) | 20h–23h | 18 00 08 A5. Один сброс ожидаем |
| [core_stack.hex](../../tests/fixtures/core_stack.hex) | 20h–27h | 00 1F 0F 19 5A 01 07 A5 |
| [sleep_eeprom.hex](../../tests/fixtures/sleep_eeprom.hex) | 20h–22h и окно EEPROM | EEPROM по адресу 00 содержит 5A |
| [timer_probe.hex](../../tests/fixtures/timer_probe.hex) | 20h–2Fh | 2Fh = A5. Сравнивайте фазы отдельно |
| [timer0_phase.hex](../../tests/fixtures/timer0_phase.hex) и [timer1_phase.hex](../../tests/fixtures/timer1_phase.hex) | 20h–26h и 20h соответственно | Только при расхождении показаний таймеров |

## Г. Два аналоговых входа

Оставьте питание и MCLR. Установите [analog_checks.hex](../../tests/fixtures/analog_checks.hex). Добавьте два отдельных VDC с общим минусом на земле. Плюс первого идёт к GP0 (7), второго к GP1 (6). GP2 оставьте свободным.

| Опыт | GP0 | GP1 |
|---|---:|---:|
| Г1 | 3,75 В | 3,00 В |
| Г2 | 2,00 В | 4,00 В |

Для каждой строки начните с остановленной схемы. Через 2 мс или позже на паузе запишите 20h–2Fh. Последний байт должен быть A5. Сравнивайте бит 6 CMCON в 20h–27h и результаты АЦП в 28h–2Dh. Задавайте напряжения отдельно. Например, в Г1 на GP0 должно быть 3,75 В, а на GP1 одновременно 3,00 В.
