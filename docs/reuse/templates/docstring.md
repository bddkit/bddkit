# Passing a doc string to a template

A template takes a doc string when it carries `@docstring(<name>)`. The caller's doc string is interpolated in the caller's scope and put into the variable `<name>` of the template. The value has the outer newlines that Gherkin puts around a doc string removed, so a call and an `Examples` cell bind the same text.

```gherkin
# steps/product.feature
@docstring(payload)
Scenario: I create a product with:
  Given the request body is:
    """
    <<payload>>
    """
  When I request "/products" using HTTP POST

# features/products.feature
When I create a product with:
  """
  {"sku": "<<sku>>"}
  """
```

These are exit 2, before the first request:

- A call with a doc string to a template without `@docstring`.
- A call without a doc string to a template that has it.
- A table at any template call.
- A `@docstring` name that is also a parameter of the template.
- A call from a macro body to a template that has `@docstring`, with or without a doc string on the macro step.
- `<<name>>` of the `@docstring` variable inside the doc string of a plugin step that takes its doc string as written (a script for `exec`, for example). The text would not be replaced there. The refusal holds for a call and for a [run of the template on its own](runs.md).

In a run on its own, the doc string is the cell of the `Examples` column named like `<name>`. The column is required: without it the run is exit 2 and the message says which column is missing.

## Known limit

A secret value that reaches a template through its doc string is hidden only when it is as long as `privacy.min_length` (see [privacy](../../privacy.md)). A shorter one shows in the text of a failure.
