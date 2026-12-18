# The texts of the shell (spec 23.1).
shell-name = Desktop shell

# Rachi.Ui Badge: a number above the limit the caller gave.
badge-over-max = { $max }+

# The bar (05.10, D-006). The names are what a screen reader says.
bar-name-top = Bar, top
bar-name-bottom = Bar, bottom

# The clock. The two formats are patterns of Qt (HH hours, mm minutes, ddd and dddd the day of the week,
# d the day, MMM and MMMM the month, yyyy the year): a translation changes the order, the names of days
# and months come from the language itself.
bar-clock-time-format = HH:mm
bar-clock-date-format = ddd, d MMM
bar-date-name-format = dddd, d MMMM yyyy
bar-clock-name = Time: { $time }
bar-date-name = Date: { $date }

bar-workspaces-name = Workspaces
bar-workspace-name = Workspace { $number }
bar-workspace-current-name = Workspace { $number }, current

bar-layout-name = Keyboard layout: { $layout }

# A share in percent, next to an icon: the volume, the battery.
bar-percent = { $percent }%
bar-battery-name = Battery: { $percent } %
bar-battery-charging-name = Battery: { $percent } %, charging

bar-network-wifi-name = Wi-Fi: { $name }
bar-network-wired-name = Wired network
bar-network-off-name = No network

bar-volume-name = Volume: { $percent } %
bar-volume-muted-name = Sound is muted

bar-microphone-name = The microphone is in use

bar-media-name = Playing: { $title }

# The limit of an AI agent account: the share used and the time until it starts again.
bar-agents-usage = { $agent } { $percent }%
bar-agents-name = { $agent }: { $percent } % of the limit used
bar-agents-reset-days = resets in { $days } d { $hours } h
bar-agents-reset-hours = resets in { $hours } h { $minutes } min

# D-007: what the islands that open say they are, and the name of the open island.
bar-island-name = Island
bar-island-agents-name = Open the agents
bar-island-center-name = Open the island
bar-island-end-name = Open the controls

# D-007: the open island. Its close button, the sections of the end island and what is in them.
island-close = Close
island-controls-name = Controls
island-sound-name = Sound of programs
island-wifi = Wi-Fi
island-wifi-on-name = Wi-Fi, { $network }
island-bluetooth = Bluetooth
island-dnd = Quiet
island-dnd-name = Do not disturb
island-volume-name = Volume
island-controls-empty = Nothing to control here yet
island-sound-program-name = Volume of { $program }
island-sound-empty = No program is playing sound
# D-007: the sections of the central island, and what its resting face says of them.
island-music-name = Music
island-music-empty = Nothing is playing
island-music-play = Play
island-music-pause = Pause
island-music-previous = Previous
island-music-next = Next
island-music-shuffle = Shuffle
island-timer-name = Timer
island-timer-mode-timer = Timer
island-timer-mode-pomodoro = Pomodoro
island-timer-mode-stopwatch = Stopwatch
island-timer-start = Start
island-timer-stop = Stop
island-timer-ended = Time is up
island-timer-minutes-name = Minutes
bar-timer-name = Timer, { $time } left
bar-timer-ended-name = Timer, time is up
bar-stopwatch-name = Stopwatch, { $time }
bar-event-timer-title = Timer
bar-event-timer-detail = time is up
bar-event-battery-title = Battery
bar-event-charging-detail = charging, { $percent }
bar-event-low-detail = { $percent } left
bar-event-device-detail = connected
island-agents-name = Agents
island-agents-session = Session
island-agents-weekly = Week
island-agents-limit-name = { $limit }: { $percent } % of the limit used
island-agents-week-used = Week: { $percent }
island-agents-empty = No agent account is set up
island-system-name = System
island-system-load = Processor
island-system-memory = Memory
island-system-temperature = Temperature
island-system-network = Network
island-system-memory-value = { $used } of { $total } GB
island-system-degrees = { $degrees } °C
island-system-rate-bytes = { $rate } B/s
island-system-rate-kilobytes = { $rate } KB/s
island-system-rate-megabytes = { $rate } MB/s
island-system-none = —
island-system-card-name = { $label }: { $value }
island-system-empty = No readings of the machine
# Notifications (T63): the island with the bell, its section (the history) and the card the centre opens into.
bar-island-notify-name = Open the notifications
bar-notify-name = Notifications, new: { $count }
bar-notify-urgent-name = Notifications, new: { $count }, an urgent one among them
island-notify-name = Notifications
island-alert-name = Notification
island-notify-close = Close the notification
island-notify-clear = Clear all
island-notify-count = Total: { $count }
island-notify-empty = Nothing new
island-notify-none = The notification service does not answer
island-notify-more = And { $count } more
island-notify-waiting = { $count } more waiting
island-toasts-name = New notifications
