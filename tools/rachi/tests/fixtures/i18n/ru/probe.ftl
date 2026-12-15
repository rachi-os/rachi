# Catalogs of the tests of `rachi i18n` and of the shell host; never shipped.
-product = RachiOS
greeting = Привет, { $name }, это { -product }
windows = { $count ->
    [0] Нет окон
    [one] { $count } окно
    [few] { $count } окна
   *[many] { $count } окон
} на { $output }
only-english = Только по-английски
