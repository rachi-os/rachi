# The texts of rachi-ui-gallery (spec 17.2). `rachi i18n build` turns them into fixtures/<lang>.json.
gallery-title = Rachi.Ui gallery
gallery-pages = { $count ->
    [0] No page yet
    [one] { $count } page
   *[other] { $count } pages
}

# The accessible name of the bars on the BarPanel page.
gallery-bar-name = Bar

# Badge: a number above the limit the caller gave (the component asks for this id).
badge-over-max = { $max }+
# The Badge page: the row that carries a count, and the name of a dot.
gallery-badge-row = Unread messages
gallery-badge-new = New
