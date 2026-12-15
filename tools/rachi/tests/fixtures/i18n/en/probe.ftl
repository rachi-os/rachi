# Catalogs of the tests of `rachi i18n` and of the shell host; never shipped.
-product = RachiOS
greeting = Hello, { $name }, this is { -product }
windows = { $count ->
    [0] No window
    [one] { $count } window
   *[other] { $count } windows
} on { $output }
only-english = Only in English
