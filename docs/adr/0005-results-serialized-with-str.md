# Exec results are returned as the SQF `str` of the return value

The Addon converts every return value with `str` (and `nil` with the literal `"nil"`) and sends that text back, rather than mapping SQF types into structured JSON. This keeps the Addon tiny and gives Claude the same text a developer sees in the debug console, which it can read directly. The trade-off is that results are not machine-typed, and `"nil"` cannot be told apart from a failed script until SQF error reporting exists.
