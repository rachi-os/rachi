# The texts of the shell (spec 23.1).
shell-name = Оболочка рабочего стола

# Rachi.Ui Badge: a number above the limit the caller gave.
badge-over-max = { $max }+

# The bar (05.10, D-006). The names are what a screen reader says.
bar-name-top = Панель, сверху
bar-name-bottom = Панель, снизу

# The clock. The two formats are patterns of Qt (HH hours, mm minutes, ddd and dddd the day of the week,
# d the day, MMM and MMMM the month, yyyy the year): a translation changes the order, the names of days
# and months come from the language itself.
bar-clock-time-format = HH:mm
bar-clock-date-format = ddd, d MMM
bar-date-name-format = dddd, d MMMM yyyy
bar-clock-name = Время: { $time }
bar-date-name = Дата: { $date }

bar-workspaces-name = Рабочие столы
bar-workspace-name = Рабочий стол { $number }
bar-workspace-current-name = Рабочий стол { $number }, текущий

bar-layout-name = Раскладка клавиатуры: { $layout }

# A share in percent, next to an icon: the volume, the battery.
bar-percent = { $percent } %
bar-battery-name = Батарея: { $percent } %
bar-battery-charging-name = Батарея: { $percent } %, заряжается

bar-network-wifi-name = Wi-Fi: { $name }
bar-network-wired-name = Проводная сеть
bar-network-off-name = Нет сети

bar-volume-name = Громкость: { $percent } %
bar-volume-muted-name = Звук выключен

bar-microphone-name = Микрофон используется

bar-media-name = Играет: { $title }

# The limit of an AI agent account: the share used and the time until it starts again.
bar-agents-usage = { $agent } { $percent } %
bar-agents-name = { $agent }: использовано { $percent } % лимита
bar-agents-reset-days = сброс через { $days } д { $hours } ч
bar-agents-reset-hours = сброс через { $hours } ч { $minutes } мин

# D-007: what the islands that open say they are, and the name of the open island.
bar-island-name = Остров
bar-island-agents-name = Раскрыть агентов
bar-island-center-name = Раскрыть остров
bar-island-end-name = Раскрыть управление

# D-007: the open island. Its close button, the sections of the end island and what is in them.
island-close = Закрыть
island-controls-name = Управление
island-sound-name = Звук программ
island-wifi = Wi-Fi
island-wifi-on-name = Wi-Fi, { $network }
island-bluetooth = Bluetooth
island-dnd = Тишина
island-dnd-name = Не беспокоить
island-volume-name = Громкость
island-controls-empty = Здесь пока нечем управлять
island-sound-program-name = Громкость: { $program }
island-sound-empty = Ни одна программа не играет звук
# D-007: the sections of the central island, and what its resting face says of them.
island-music-name = Музыка
island-music-empty = Ничего не играет
island-music-play = Играть
island-music-pause = Пауза
island-music-previous = Назад
island-music-next = Дальше
island-music-shuffle = Вперемешку
island-timer-name = Таймер
island-timer-mode-timer = Таймер
island-timer-mode-pomodoro = Помодоро
island-timer-mode-stopwatch = Секундомер
island-timer-start = Старт
island-timer-stop = Остановить
island-timer-ended = Время вышло
island-timer-minutes-name = Минуты
bar-timer-name = Таймер, осталось { $time }
bar-timer-ended-name = Таймер, время вышло
bar-stopwatch-name = Секундомер, { $time }
bar-event-timer-title = Таймер
bar-event-timer-detail = время вышло
bar-event-battery-title = Батарея
bar-event-charging-detail = заряжается, { $percent }
bar-event-low-detail = осталось { $percent }
bar-event-device-detail = подключено
island-agents-name = Агенты
island-agents-session = Сессия
island-agents-weekly = Неделя
island-agents-limit-name = { $limit }: использовано { $percent } % лимита
island-agents-week-used = Неделя: { $percent }
island-agents-empty = Аккаунты агентов не настроены
island-system-name = Система
island-system-load = Процессор
island-system-memory = Память
island-system-temperature = Температура
island-system-network = Сеть
island-system-memory-value = { $used } из { $total } ГБ
island-system-degrees = { $degrees } °C
island-system-rate-bytes = { $rate } Б/с
island-system-rate-kilobytes = { $rate } КБ/с
island-system-rate-megabytes = { $rate } МБ/с
island-system-none = —
island-system-card-name = { $label }: { $value }
island-system-empty = Нет показаний системы
# Notifications (T63): the island with the bell, its section (the history) and the card the centre opens into.
bar-island-notify-name = Раскрыть уведомления
bar-notify-name = Уведомления, новых: { $count }
bar-notify-urgent-name = Уведомления, новых: { $count }, среди них срочное
island-notify-name = Уведомления
island-alert-name = Уведомление
island-notify-close = Закрыть уведомление
island-notify-clear = Очистить всё
island-notify-count = Всего: { $count }
island-notify-empty = Ничего нового
island-notify-none = Служба уведомлений не отвечает
island-notify-more = И ещё { $count }
island-notify-waiting = В очереди ещё { $count }
island-toasts-name = Новые уведомления
