# Проверки T01–T19

[Запуск тестов](build.md) · [Ручная проверка](../checks/start.md) · [План](../../PLAN.md)

Коды связывают опыты и функции тестов. Найдите имя в src или tests. Для одного теста укажите часть имени, например `cargo test --locked --all-features t07`. Убедитесь, что Cargo выполнил хотя бы один тест.

Таблица сохраняет результаты базовой проверки 0.29.25. «Частично» означает, что осталась ручная проверка или опыт на другой платформе. Текущие задачи перечислены в [плане](../../PLAN.md).

## Что добавилось в alpha.11

В `tests/peripherals.rs` добавлены четыре теста. Они проверяют поведение [модели при совпадении событий](../reference/pic.md#если-запись-и-событие-совпали).

| Тест | Что проверяет |
|---|---|
| `timer_flags_survive_writes_to_other_bits` | Запись в соседний бит сохраняет флаг переполнения |
| `timer_event_wins_only_on_the_overflow_cycle` | Повторное переполнение учитывается, а на следующем цикле флаг можно сбросить |
| `simultaneous_adc_and_timer1_survive_indirect_pir1_clear` | При очистке PIR1 через INDF сохраняются оба события |
| `simultaneous_pir1_write_can_clear_eeif_but_eeprom_commits` | При сбросе EEIF байт всё равно записывается в EEPROM |

## Базовые проверки

| Код | Результат | Проверки и границы |
|---|---|---|
| T01 | Пройдено | t01_opcodes, arithmetic_all_operands, byte_ops_destinations_flags_and_boundaries, bits_and_conditional_skips. Команды, флаги, границы и пропуски. |
| T02 | Пройдено | t02_banks_and_indirection, pcl_pipeline_and_pages, circular_stack_ninth_push_overwrites_first, nested_calls_and_interrupt_return. |
| T03 | Пройдено | t03_timer0_write_delay_all_dividers, t03_timer1_full_period_and_prescalers. Периоды счёта и переполнения. Точные фазы после отдельных записей остаются отдельным вопросом. |
| T04 | Пройдено | t04_timer0_vector_and_retfie. Вход в обработчик и возврат. |
| T05 | Пройдено | t05_minimal_hex_via_button_shortcut_and_drop. Кнопка открытия, сочетание клавиш и перетаскивание дали PC 0 и 20 тактов за 10 команд. reject_bad_records и failed_hex_drop_preserves_debug_session_and_ignores_shortcuts отдельно проверяют отказы и сохранение сеанса. |
| T06 | Пройдено | split_words_extended_addresses_and_eeprom, calibration_and_fetch_wrap, debugger_explains_virtual_calibration_and_missing_irq_vector. |
| T07 | Пройдено | t07_separate_registers_and_uncertain_latch. До фронта защёлки сохраняется 01, затем появляется 3F. |
| T08 | Пройдено | t07_t08_switch_led_seven_off_live. Во время OFF сохраняется возможность обновить защёлку. |
| T09 | Пройдено | t09_reconnect_low_then_latch_only_the_decimal_point. При возврате JP3 на низком GP2 значение и время сохраняются, следующий фронт выводит 80. |
| T10 | Пройдено | t10_unknown_data_until_eight_new_bits. Отключение линии данных и восстановление после восьми битов. |
| T11 | Пройдено | t11_both_s2_modes_and_repeated_buttons и jp4_and_jp1_disconnect_input_buttons. |
| T12 | Частично | t12_one_khz_without_timer_jitter подтверждает 1 кГц. timer_interrupt_firmware_and_hot_piezo проверяет переключение и конфликт на отдельном тоне около 977 Гц. Осталось прослушивание на устройстве. |
| T13 | Пройдено | t13_speed_changes_wall_time_only и t07_t08_switch_led_seven_off_live. На паузе JP5 не продвигает часы. При 1× и 2× сравниваются PC, такты и индикатор после каждого события S1. Время подаётся тестом, производительность проверяется в T17. |
| T14 | Частично | build_install_and_failed_rebuild. Папка с пробелами и кириллицей, сборка, экспорт, чтение HEX с диска, сравнение листинга, индикатора и тактов после 150 команд. Повторная сборка с ошибкой блокирует экспорт. При недоступном GPASM отдельно проверены показ ошибки и загрузка HEX. Осталось оценить текст сообщения на Windows. |
| T15 | Частично | over_and_into_match_execution, pc_link_scrolls_to_an_offscreen_hex_breakpoint, debugger_keeps_height_when_switching_tabs. t15_paused_call_survives_debug_toggle_and_resize проверяет скрытие панели, размеры 800 × 500 и 1100 × 610, F10 и F11 при 125% в egui. На реальном окне проверить изменение размера и скрытие панели на остановленном CALL. |
| T16 | Пройдено | t16_write_busy_read_interrupt_and_reset, t16_reject_bad_key_missing_wren_and_interrupted_sequence, mclr_retains_completed_eeprom_write_until_restart. |
| T17 | Частично | На Linux проверены [темп обоих видов платы, пауза и сигнал PIEZO](timing.md). Для проверки очереди звука запустите audio::tests::t17. Для измерения используйте t17_views_measure в release. Подробности и ручной тест в [инструкции T17](../checks/t17.md). Осталось проверить реальное окно и физический звук. |
| T18 | Частично | Проверены программные кадры 1100 × 610, отдельные компоненты при разных масштабах и автономная сборка тестов Linux. Нужен запуск на целевых системах, включая NixOS и Windows, с масштабом 125%. |
| T19 | Частично | reject_bad_records, file_limit_includes_exact_boundary_and_rejects_directories, oversized_asm_paste_keeps_the_selection_and_build, t19_cancelled_build_never_replaces_the_board. Отмена до приёма результата сохраняет черновик и прежнюю плату. Остановка долгого процесса проверена отдельно на Linux. На Windows этот сценарий не проверен. |

## Редактор и COM · alpha.9–alpha.10

- При вводе текста и закрытии окна в одном кадре проверяется сохранность черновика после отмены выхода.
- При перетаскивании файла, Ctrl+O и переходе на HEX проверяется последний введённый символ. Отложенный щелчок не должен попадать в диалог.
- На Linux открытие ASM сохраняет подключение. Замена платы освобождает порт, очищает очередь и оставляет PIC на паузе. Для проверки используется псевдотерминал.

Сценарии редактора находятся в `src/gui/tests.rs`, проверки порта — в `src/gui/port.rs`.
