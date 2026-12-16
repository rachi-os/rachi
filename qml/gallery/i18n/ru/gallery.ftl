# The texts of rachi-ui-gallery (spec 17.2). `rachi i18n build` turns them into fixtures/<lang>.json.
gallery-title = Галерея Rachi.Ui
gallery-pages = { $count ->
    [0] Страниц пока нет
    [one] { $count } страница
    [few] { $count } страницы
   *[many] { $count } страниц
}

# The accessible name of the bars on the BarPanel page.
gallery-bar-name = Панель

# Badge: a number above the limit the caller gave (the component asks for this id).
badge-over-max = { $max }+
# The Badge page: the row that carries a count, and the name of a dot.
gallery-badge-row = Непрочитанные сообщения
gallery-badge-new = Новое

# LiveIsland: the close button (the component asks for this id).
island-close = Свернуть
# The Island page: its name, the placeholder sections and what stands in them.
gallery-island-name = Остров
gallery-island-placeholder = Этот раздел ещё не сделан
gallery-island-controls = Управление
gallery-island-volume = Громкость
gallery-island-music = Музыка
gallery-island-notifications = Уведомления
gallery-island-timer = Таймер
gallery-island-system = Система
gallery-island-agents = Агенты
