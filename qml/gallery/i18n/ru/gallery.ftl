# The texts of rachi-ui-gallery (spec 17.2). `rachi i18n build` turns them into fixtures/<lang>.json.
gallery-title = Галерея Rachi.Ui
gallery-pages = { $count ->
    [0] Страниц пока нет
    [one] { $count } страница
    [few] { $count } страницы
   *[many] { $count } страниц
}
