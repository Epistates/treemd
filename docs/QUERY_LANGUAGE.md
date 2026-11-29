# treemd Query Language (tql)

> **Status**: Reference for the language as treemd ships it. Constructs that
> do not exist are marked **Not implemented** and name the working
> alternative where there is one.
> **Goal**: jq-like querying for Markdown, with maximum DX and utility

`treemd --query-help` prints a shorter summary of the same language.

## Design Philosophy

1. **jq-compatible where sensible** - Same operators for same operations
2. **Markdown-native selectors** - `.h1`, `.code`, `.link` feel natural
3. **Composable** - Pipes and filters work like jq
4. **Progressive complexity** - Simple things are simple, complex things possible
5. **Clear error messages** - Parse errors point at the offending token
6. **Unix philosophy** - Plays well with other tools via pipes

## Quick Reference

```bash
# Basic selectors
treemd -q '.h2' doc.md                          # All h2 headings
treemd -q '.code[rust]' doc.md                  # Rust code blocks
treemd -q '.link' doc.md                        # All links

# Filtering
treemd -q '.h2 | select(contains("API"))' doc.md

# Hierarchy
treemd -q '.h1[Features] > .h2' doc.md          # h2s directly under Features

# Properties
treemd -q '.h2 | text' doc.md                   # Just heading text
treemd -q '.link | url' doc.md                  # Just URLs

# Content extraction
treemd -q '.h1[Installation] | content' doc.md  # Section content

# Counting
treemd -q '.h2 | count' doc.md                  # Number of h2s
```

---

## Element Selectors

### Headings

| Selector | Description | Example |
|----------|-------------|---------|
| `.h` | All headings (any level). Aliases: `.heading`, `.headings`, `.header` | `.h` |
| `.h1` - `.h6` | Headings at specific level | `.h2` |
| `.h[text]` | Headings whose text contains `text`, ignoring case | `.h[Install]` |
| `.h["text"]` | Headings whose whole text is `text`, ignoring case | `.h["Getting Started"]` |
| `.h[/regex/]` | Headings whose text matches the regex, minding case | `.h[/Chapter \d+/]` |
| `.h1[text]` | Level + text filter combined | `.h1[Features]` |

A bracketed word is matched as text, keywords included, so `.h[end]` finds
"The End". Everything up to the `]` is the text, spaces and punctuation
included: `.h[Getting Started]`, `.h[Tips, Tricks]`, `.h[What's New]`,
`.code[c++]`, `.code[objective-c]`. Brackets inside the text are matched, so
`.h[Array[T]]` filters on `Array[T]`. Text that starts with a quote is a
quoted filter, and has to be quoted as a whole.

A filter written between slashes is a regex: `.h[/Chapter \d+/]`. It minds
case, as `matches` does, so write `(?i)` in it to ignore case. The pattern
ends at the `/` before the `]`, so it can hold a `/` or a character class
such as `[0-9]`. A pattern that is not a valid regex is a parse error (exit
`3`). Text that starts with a slash but does not end with one, as in
`.h[/usr/bin]`, is ordinary text. Filters can follow one another, and an
index comes last: `.h[/\d/][chapter][0]`.

### Code Blocks

| Selector | Description | Example |
|----------|-------------|---------|
| `.code` | All code blocks | `.code` |
| `.code[lang]` | Code blocks with language (whole-string, case-insensitive) | `.code[rust]` |
| `.code["lang"]` | Same, explicit string | `.code["python"]` |
| `.code[/regex/]` | Code blocks whose language matches the regex | `.code[/^(js\|ts)$/]` |

A bracket filter on `.code` matches the **language**, never the block body.
To search bodies, use `.code | select(contains("TODO"))`.

`.start_line` and `.end_line` are the opening and closing fence rows, counting
from 1, including for a block nested in a list item or a blockquote.

### Links

| Selector | Description | Example |
|----------|-------------|---------|
| `.link` | All links. Alias: `.a` | `.link` |
| `.link[anchor]` | Anchor links only | `.link[anchor]` |
| `.link[external]` | External URLs only | `.link[external]` |
| `.link[relative]` | Relative file links | `.link[relative]` |
| `.link[wikilink]` | Wikilinks `[[...]]` | `.link[wikilink]` |

The four type names filter by type only on links. On anything else they are
ordinary text filters, so `.h[external]` finds "External APIs".

### Other Elements

| Selector | Aliases | Description |
|----------|---------|-------------|
| `.img` | `.image`, `.images` | All images (see caveats below) |
| `.table` | `.tables` | All tables |
| `.list` | `.ul`, `.ol`, `.lists` | All lists |
| `.blockquote` | `.quote`, `.bq` | All blockquotes |
| `.para` | `.p`, `.paragraph` | All paragraphs |
| `.frontmatter` | `.fm`, `.meta`, `.yaml` | YAML front matter, or TOML between `+++` lines, as an object |

`.img` finds images written standalone, inline in a sentence, in a heading,
inside a blockquote, wrapped in a link, and in a list item whether the list is
tight or loose. A heading's image is not part of its text: `# Title ![a](a.png)`
is `.h1` text `Title`, slug `title`.

`.list` reports every list in document order, a nested list right after the
list that holds it. A nested list is its own entry rather than text in its
parent item's `.content`, so `- outer` holding `- inner` gives two lists, one
item each.

### Document

| Selector | Description |
|----------|-------------|
| `.` | Entire document |
| `. \| stats` | Document statistics |

### Selectors After a Pipe

A selector does not always mean "everywhere in the document":

- **On a heading, it looks inside that heading's section**, the same as `>>`.
  `.h2[0] | .code` is the code under the first h2, and
  `.h | {title: .text, code: [.code | .lang]}` lists the languages in each
  section, subsections included. `.frontmatter` belongs to the document and
  is the same from anywhere.
- **On a value that has a key or property of the same name, it reads that
  key.** `.fm | .image` is the front matter's `image` field, and
  `{p: 1} | .p` is `1`, not every paragraph. On the document itself the
  selector always wins.

---

## Hierarchy Navigation

```bash
# Direct children (CSS > combinator)
.h1 > .h2                    # h2s that are direct children of h1s
.h1[Features] > .h2          # h2s directly under "Features"
.h1 > .code                  # code in each h1's own body, before its first subheading

# Descendants
.h1 >> .h2                   # h2s anywhere under h1s (any depth)
.h1[Features] >> .code       # code blocks anywhere under Features
.h1 >> .link                 # all links under any h1 section
.h2[Install] > .table        # works for tables, lists, images, paragraphs, quotes too
```

`>` is the hierarchy operator only between two selectors. Between anything
else it is greater-than, so `select(2 > .level)` and
`select(3 > .level and .level > 1)` are comparisons. On an object whose keys
are named like selectors, each name reads its key, so
`{code: 3, link: 2} | .code > .link` compares too.

### Heading Relationships

Six functions walk the outline from a heading. Each yields headings as a
stream, and nothing where there is nothing to yield:

```bash
.h3 | parent | text          # The heading each h3 sits under
.h1[0] | children | text     # Headings directly under the first h1
.h1[0] | descendants | count # Every heading in its section, at any depth
.h2[0] | siblings | text     # The other children of the same parent
.h2[0] | next | text         # The sibling after it
.h2[1] | prev | text         # The sibling before it
children | text              # On the document: the top-level headings
```

| Function | Yields |
|----------|--------|
| `parent` | The nearest heading above at a shallower level, or nothing |
| `children` | The headings directly under it |
| `descendants` | Every heading under it, at any depth, as `>> .h` does |
| `siblings` | The other children of its parent, in document order |
| `next`, `prev` | The sibling after it, or before it, or nothing |

A heading with no parent is a child of the document, so top-level headings
are each other's siblings, and on the document itself `children` and
`descendants` start from the top. On anything else these functions fail
with `Type error: expected heading, found code`.

`.children` and `.parent` are also heading properties, which give one value
where the functions give a stream: `.children` is an array (empty when there
are none), and `.parent` is a heading or `null`.

```bash
.h1[0].children[] | .text    # Direct child headings of the first h1
.h3 | .parent | .text        # The heading each h3 sits under
```

---

## Indexing and Slicing

```bash
# Single element access
.h2[0]                       # First h2 (0-indexed)
.h2[-1]                      # Last h2
.h2[2]                       # Third h2

# Slicing (like Python/jq)
.h2[0:3]                     # First three h2s (indices 0, 1, 2)
.h2[:3]                      # Same as above
.h2[2:]                      # From third h2 to end
.h2[-2:]                     # Last two h2s
.h2[1:][0]                   # A second index picks from what the first left

# Table access
.table[0]                    # First table
.table[0].rows[0]            # First row of first table
.table[0].rows[0][1]         # Second cell of first row
.table[0].rows[][0]          # First cell of every row
```

After an expression that yields several arrays, an index applies to each one,
as in jq: `.table[0].rows[][0]` takes the first cell of every row. After
anything else it picks from the results, so `(.h | select(.level == 2))[0]`
is the first matching heading.

On an array, again as in jq, a slice is an array (`[1, 2, 3] | .[1:]` is
`[2, 3]`), and an index past either end is `null`. A string slices by
character: `"treemd" | .[0:4]` is `"tree"`. A slice of selector results, such
as `.h2[0:3]`, stays a stream of elements.

---

## Iteration

The `[]` operator without index iterates over all elements:

```bash
.h[]                         # Every heading
.h[] | text                  # Text of each heading (one per line)
.table[].rows[]              # All rows of all tables
.code[] | lang               # Language of each code block
[1, 2] | .[]                 # Items of an array
{a: 1, b: 2} | .[]           # Values of an object
.fm[]                        # Each front matter value
```

---

## Pipes and Composition

Pipes (`|`) chain operations, passing output to input:

```bash
.h2 | text                   # Get text property of h2s
.h2 | select(contains("API")) # Filter h2s
.h2 | text | upper           # Uppercase heading text
.h2 | count                  # Count h2s
.code | select(.lang == "rust") | text  # Rust code content
```

### Streams and Collection Functions

A selector yields a **stream**, one value per match, and most stages run once
per value: `.h2 | text` runs `text` on each heading. Collection functions are
different. After a stream they run **once on all of it**:

```bash
.h | count                   # Number of headings, not 1 per heading
.h | text | join(", ")       # One line, every heading
.h | sort_by(.level) | text  # Sorted, still one per line
.h[Missing] | count          # 0
```

The collection functions are `count`, `length`, `first`, `last`, `nth`,
`limit`, `skip`, `sort`, `sort_by`, `unique`, `reverse`, `group_by`, `join`,
`min`, `max`, `add`, `any`, `all`, `levels`, `langs`, `types` and `stats`. The
ordering ones (`sort`, `sort_by`, `unique`, `reverse`, `limit`, `skip`) hand
back a stream, so a pipe can carry on per value after them.

Given a single value they work on that value, so `[.h2] | count` counts the
array and `.h1[0].text | count` counts characters. Whether something is a
stream depends on the query, not on how many matches the document happens to
have: `.h1.text | count` counts h1s even when there is one. Inside an object
or a `select`, the input is a single value again, so
`.h | {n: (.children | count)}` gives each heading's child count.

A stage that starts with a collection function works on the whole stream
too, whatever follows the function:

```bash
.h | count > 3               # One true or false
.h | count + 1               # One number
.h | first.text              # The first heading's text
.h | sort_by(.level)[0]      # The shallowest heading
.h | sort_by(.level).text    # Every heading's text, shallowest first
.h | if count > 3 then "long" else "short" end
```

Two things keep a function to each value. Parentheses do:
`.h | (count)` counts each heading on its own. And an ordering function
under an operator works on each value, so
`.h | text | limit(3) + "..."` shortens each heading's text.

The outline functions `children`, `siblings` and `descendants` yield a
stream themselves, from one heading or from many, so
`.h1[0] | children | count` counts the first h1's children.

### Multiple Outputs

Comma generates multiple outputs:

```bash
.h1, .h2                     # Both h1s and h2s
.code[rust], .code[python]   # Rust and Python code
(.h1, .h2) | text            # The text of both
```

A comma separates whole queries, so it binds more loosely than `|`:
`.h1 | text, .h2` is `(.h1 | text)` then `.h2`. Inside parentheses a comma
yields what each side does, in turn, so the rest of the pipeline applies to
all of it: `(.h1, .h2) | text`, `(.h3, .h4) | count`. Selectors listed this
way can lead a hierarchy too: `(.h1, .h2) > .code`.

---

## Property Access

### Heading Properties

| Property | Type | Description |
|----------|------|-------------|
| `.text` | string | Heading text content |
| `.level` | number | Heading level (1-6) |
| `.offset` | number | Byte offset in source |
| `.line` | number | The heading's own line (1-indexed), as `-l -n` reports it |
| `.content` | string | Section body: everything under the heading, subsections included, up to the next heading at the same or a shallower level |
| `.md` | string | Raw markdown of the section, heading line and subsections included |
| `.slug` | string | The heading's anchor, in the config's `slug_style`. With `github`, a repeated heading is numbered (`setup-1`) |
| `.children` | array | Headings directly under this one |
| `.parent` | heading or null | Nearest heading above at a shallower level |

### Code Block Properties

| Property | Type | Description |
|----------|------|-------------|
| `.lang` | string? | Language identifier |
| `.text` | string | Code content |
| `.lines` | number | Line count |
| `.start_line` | number | Line of the opening fence (1-indexed) |
| `.end_line` | number | Line of the closing fence (1-indexed) |

### Link Properties

| Property | Type | Description |
|----------|------|-------------|
| `.text` | string | Display text |
| `.url` | string | Target URL/path |
| `.type` | string | "anchor", "relative", "wikilink", "external" |
| `.offset` | number | Byte offset in source |

### Table Properties

| Property | Type | Description |
|----------|------|-------------|
| `.headers` | array | Header row |
| `.rows` | array | Data rows |
| `.cols` | number | Column count |
| `.alignments` | array | Column alignments |

### Image Properties

| Property | Type | Description |
|----------|------|-------------|
| `.src` | string | Image source URL |
| `.alt` | string | Alt text |
| `.title` | string? | Title attribute, `null` when the image has none |

### Other Properties

| Value | Properties |
|-------|------------|
| List | `.items` (array of item text), `.ordered` |
| Paragraph, blockquote | `.text` |
| Document | `.heading_count`, `.word_count`, `.text` |
| Object, front matter | any key, as `.key` |

Asking an element for a property it does not have is an error,
`Property 'nme' not found on heading`, rather than `null` as in jq. Objects
and front matter are the exception: a missing key is `null`.

### Properties by Bare Name

After a pipe, a property can be written without its dot: `.img | alt` is
`.img | .alt`, and `.h | level` is `.h | .level`. That holds for any name
that is not a function, on any input that has a property or key of that
name, front matter and objects included (`.fm | title`).

A function of the same name comes first. Most give what the property does
(`text`, `url`, `lang`, `content`, `md`), but `type` names the kind of value
(`.link | type` is `link`, where `.link | .type` is `external`) and
`children` and `parent` yield a stream (see
[Heading Relationships](#heading-relationships)). A name that is neither a
function nor a property of the input is `Unknown function`.

---

## Filtering with `select()`

The `select(condition)` function filters elements:

```bash
# Text matching (contains, startswith and endswith ignore case)
.h | select(contains("API"))           # Headings containing "API"
.h | select(startswith("Chapter"))     # Headings starting with "Chapter"
.h | select(endswith("Guide"))         # Headings ending with "Guide"
.h | select(matches("[0-9]+"))         # Headings matching a regex (case-sensitive)

# Property comparison
.h | select(.level >= 2)               # h2 and deeper
.h | select(.level == 2)               # Only h2s
.code | select(.lang == "rust")        # Rust code blocks
.code | select(.lang != null)          # Code blocks with language
.link | select(.type == "external")    # External links only

# Compound conditions
.h | select(.level >= 2 and contains("API"))
.code | select(.lang == "rust" or .lang == "python")
.h | select(not contains("deprecated"))
.h | select(contains("deprecated") | not)

# Content-based
.code | select(.text | lines > 10)     # Long code blocks
.h | select(.content | words > 100)    # Substantial sections
.h | select(.code | count > 0)         # Sections with code
.h | select(.code | .lang == "rust")   # Sections with a Rust block
```

A condition can yield several values, as the last one does for a section
with several code blocks. The input is kept, once, when any of them is
truthy.

---

## Built-in Functions

### Collection Functions

| Function | Description | Example |
|----------|-------------|---------|
| `count` | Count values. Aliases: `length`, `len`, `size` | `.h \| count` |
| `first` | First value. Alias: `head` | `.h2 \| first` |
| `last` | Last value | `.h2 \| last` |
| `nth(n)` | Value at index `n`, negative from the end, nothing when out of range | `.h2 \| nth(3)` |
| `limit(n)` | First `n` values. Alias: `take` | `.h \| limit(5)` |
| `skip(n)` | All but the first `n`. Alias: `drop` | `.h \| skip(1)` |
| `reverse` | Reverse order | `.h \| reverse` |
| `sort` | Sort in jq's order: null, booleans, numbers, strings, arrays, objects | `.h \| text \| sort` |
| `sort_by(f)` | Sort by `f`; a string names a property | `.h \| sort_by(.level)` |
| `unique` | Drop repeated values, keeping the first of each | `.code \| lang \| unique` |
| `flatten` | Flatten one level of nested arrays | `.table \| .rows \| flatten` |
| `group_by(f)` | Object of arrays keyed by `f`; a string names a property. Alias: `group` | `.h \| group_by(.level)` |
| `min`, `max` | Smallest/largest number | `.h \| .level \| max` |
| `add` | Sum numbers, or concatenate as text | `.h \| .level \| add` |
| `keys` | Keys of an object, indices of an array | `.frontmatter \| keys` |
| `values` | Values of an object, items of an array | `.frontmatter \| values` |

### String Functions

| Function | Description | Example |
|----------|-------------|---------|
| `upper` | Uppercase. Alias: `ascii_upcase` | `.h \| text \| upper` |
| `lower` | Lowercase. Alias: `ascii_downcase` | `.h \| text \| lower` |
| `trim` | Trim whitespace | `.h \| text \| trim` |
| `split(s)` | Split string into an array | `.h \| text \| split(" ")` |
| `join(s)` | Join values with `s` | `.h \| text \| join(", ")` |
| `replace(a, b)` | Replace every `a` with `b` | `.h \| text \| replace("-", " ")` |
| `slugify` | URL-friendly slug, in the config's `slug_style` (with no numbering for repeats; use `.slug` for that) | `.h \| text \| slugify` |

### Content Functions

| Function | Description | Example |
|----------|-------------|---------|
| `text` | Get text content | `.h \| text` |
| `content` | Section content | `.h1[Install] \| content` |
| `md` | Raw markdown. Alias: `markdown` | `.h1[Install] \| md` |
| `url` | Link URL or image source. Aliases: `href`, `src` | `.link \| url` |
| `lang` | Code block language. Alias: `language` | `.code \| lang` |
| `lines` | Line count | `.code \| text \| lines` |
| `words` | Word count | `.h \| content \| words` |
| `chars` | Character count | `.h \| text \| chars` |

### Aggregation Functions

| Function | Description | Example |
|----------|-------------|---------|
| `stats` | Document statistics | `. \| stats` |
| `levels` | Heading count by level | `.h \| levels` |
| `langs` | Code block count by lang | `.code \| langs` |
| `types` | Link count by type | `.link \| types` |

`levels`, `langs` and `types` count the elements they are given, so
`.h2 | levels` is `{"h2": 3}` and `.h1[API] >> .code | langs` covers one
section. On the document, or on their own, they count the whole document.
`stats` always describes the whole document.

### Outline Functions

| Function | Description | Example |
|----------|-------------|---------|
| `parent` | The heading a heading sits under | `.h3 \| parent \| text` |
| `children` | The headings directly under it | `.h1[0] \| children` |
| `descendants` | Every heading under it | `.h1[0] \| descendants \| count` |
| `siblings` | The other children of its parent | `.h2[0] \| siblings` |
| `next`, `prev` | The sibling after or before it | `.h2[0] \| next` |

See [Heading Relationships](#heading-relationships).

### Boolean Functions

| Function | Description | Example |
|----------|-------------|---------|
| `contains(s)` | Contains substring, ignoring case. Alias: `includes` | `select(contains("API"))` |
| `startswith(s)` | Starts with, ignoring case. Alias: `starts_with` | `select(startswith("Chapter"))` |
| `endswith(s)` | Ends with, ignoring case. Alias: `ends_with` | `select(endswith("Guide"))` |
| `matches(r)` | Regex match | `select(matches("[0-9]+"))` |
| `has(key)` | Object has key | `.frontmatter \| has("draft")` |
| `empty` | Is null, or an empty string, array or object | `select(.content \| empty)` |
| `any(f)` | Any value matches | `.code \| any(.lang == "rust")` |
| `all(f)` | All values match | `.h \| all(.level <= 3)` |
| `not` | Negate | `.fm \| .draft \| not` |
| `type` | Type name: `heading`, `code`, `string`, `number`, ... | `.h[0] \| type` |

Unlike jq, `empty` is a test that returns `true` or `false`; it does not
produce an empty stream.

---

## Operators

| Operator | Meaning |
|----------|---------|
| `==`, `!=` | Equality. Values of different types are never equal: `1 == "1"` is `false`. Arrays are equal item by item and objects key by key, in whatever order the keys were written: `{a: 1, b: 2} == {b: 2, a: 1}` |
| `<`, `<=`, `>`, `>=` | Comparison. Numbers and strings compare as you would expect; values of different types follow jq's order, null < booleans < numbers < strings < arrays < objects, so `1 < "a"` is `true` |
| `and`, `or`, `not` | Logic. `not` is a prefix (`not .x`) or a pipe stage (`.x \| not`). `and` and `or` leave their right side alone when the left settles the answer, so `false and (1 / 0)` is `false` |
| `+` | Adds numbers; joins strings, arrays and objects (keys on the right win). `null + x` is `x` |
| `-` | Subtracts numbers; removes from an array every item of another: `[1, 2, 3] - [2]` is `[1, 3]` |
| `*` | Multiplies numbers. `"ab" * 3` repeats a string |
| `/` | Divides numbers. A string divided by a string splits it: `"a,b" / ","` |
| `%` | Remainder of whole numbers, as in jq: `5.9 % 3` is `2` |
| `a // b` | `a`, or `b` when `a` is null, false, `0` or empty. `b` is evaluated only then |
| `( )` | Grouping |

Any other pair of types is an error, as in jq, so `.text + 1` fails with
`Invalid operation: string ("Intro") and number (1) cannot be added` and
exits `5`. Turn a
number into text first: `.text + " " + (.level | tostring)`.

An operand can yield several values. As in jq, an operator then gives one
result for each combination, the right operand's values changing slowest:

```bash
.h2.text + "!"               # Each h2's text with a "!"
(1, 2) + (10, 20)            # 11, 12, 21, 22
.h | select(.children[].text == "Usage")   # Headings with a child "Usage"
(.code | .lang) // "none"    # Every language, or "none" if there is none
```

`a // b` is every value of `a` that is not null, false, `0` or empty, or
failing any, the values of `b`. `not`, a unary minus and the condition of an
`if` take each value of their operand in turn. Unlike jq, an operand that
yields nothing counts as `null`, so `.fm.draft != true` is `true` of a
document with no front matter and `.h2[Missing] // "none"` is `none`.

From tightest to loosest: `* / %`, `+ -`, `//`, comparisons, `== !=`, `not`,
`and`, `or`, `> >>` between selectors, `|`, `,`. A prefix `not` takes the
whole comparison after it, so `not .level == 2` is `not (.level == 2)`.

`//` differs from jq in two ways. It falls back on any falsy value, where
jq's only `null` and `false` do. And it binds tighter than a comparison,
where jq's binds looser than everything but `|` and `,`, so `2 // 1 == 1` is
`false` here and `2` in jq.

---

## Construction (JSON Output)

Build custom JSON structures:

```bash
# Object construction
{title: .h1[0].text}
{title: .h1[0].text, count: (.h | count)}

# Array construction
[.h2[].text]
[.h | {level: .level, text: .text}]

# Nested structure
[.h2[] | {title: .text, subsections: [.children[].text]}]
```

An object value that yields one value holds that value; several become an
array. Wrap a value in `[...]` when it should always be an array, as
`subsections` is above.

A key on its own takes the value of that name from the input, as in jq, so
these two are the same:

```bash
.h | {level, text}
.h | {level: .level, text: .text}
```

The two forms mix: `.link | {text, url, kind: .type}`. The name means what
`.name` means, so a selector's name selects: `.h2 | {text, code}` holds each
h2's code blocks.

Keys print in the order they were written, in every output format.

---

## Conditionals

```bash
# If-then-else
.h | if .level == 1 then "# " + .text else .text end

# Multiple conditions
.code | if .lang == "rust" then "Rust: "
       elif .lang == "python" then "Python: "
       else "Other: " end + .text

# No else: a false condition passes the input through unchanged
.h | .text | if . == "Intro" then "Introduction" end

# Fallback
.code | .lang // "unknown"       # Default if null
```

A condition that yields several values picks a branch for each, as in jq.
One that starts with a collection function takes the whole stream, so
`.h | if count > 3 then "long" else "short" end` answers once.

---

## Front Matter Access

For documents with YAML front matter:

```bash
.frontmatter                    # All front matter as object
.frontmatter.title              # Specific field
.frontmatter.tags[]             # Iterate array field
.frontmatter.author.name        # Nested field
.frontmatter | keys             # List all keys
.frontmatter | has("draft")     # Check field existence
.fm | .image                    # A key that is also an element name
.fm["draft-of"]                 # A key with a dash or a space
.fm."draft-of"                  # The same
.fm.draft // false              # A missing key is null
.fm.tags[1:]                    # A slice of an array is an array
```

As in jq, a key the front matter or an object does not have is `null`
rather than an error. An element's properties are fixed, so `.h | .nme` is
still an error.

---

## Output Formats

Queries select their format with `--query-output`, **not** `-o`. The `-o` flag
applies to `--list`/`--tree` and needs one of them, so
`treemd -q '.h2' -o json` is a usage error and exits `2`. Supported values are
`plain` (default), `json`, `json-pretty` (alias `jsonp`), `jsonl`, `md`, and
`tree`.

### Plain Text (Default)

```bash
$ treemd -q '.h2' doc.md
## Introduction
## Installation
## Usage
```

### JSON

`json` and `json-pretty` always print an array, whatever the number of
results, so a script can parse the output without knowing the count in
advance. `jsonl` prints one value per line.

```bash
$ treemd -q '.h2' --query-output json doc.md
[{"type":"heading","level":2,"text":"Introduction","line":5},{"type":"heading","level":2,"text":"Installation","line":12}]

$ treemd -q '.h2[0]' --query-output json doc.md
[{"type":"heading","level":2,"text":"Introduction","line":5}]

$ treemd -q '.h2' --query-output json-pretty doc.md   # same data, indented
$ treemd -q '.h2' --query-output jsonl doc.md         # one object per line
```

Every element carries a `type` tag. The same JSON is used when an element is
printed inside an object, as in `{a: .h1[0]} | text`.

The array wraps the results of the query, so a query that itself returns one
array, such as `[.h2 | text]`, prints `[["Introduction","Installation"]]`. Take
`.[0]` in `jq` to unwrap it.

### Line-Delimited (for Piping)

```bash
$ treemd -q '.h2 | text' doc.md
Introduction
Installation
Usage
```

### Raw Markdown

```bash
$ treemd -q '.h2[Install] | md' doc.md
## Installation

Run the following command:
...
```

### Tree Format

```bash
$ treemd -q '.h' --query-output tree doc.md
├─ # Title
├─ ## Introduction
├─ ## Installation
├─ ### Prerequisites
└─ ## Usage
```

---

## Complete Examples

### Common Operations

```bash
# List all h2 headings
treemd -q '.h2' doc.md

# Extract all rust code blocks
treemd -q '.code[rust]' doc.md

# Get all external URLs
treemd -q '.link[external] | url' doc.md

# Find headings containing "API"
treemd -q '.h | select(contains("API"))' doc.md

# Extract installation section content
treemd -q '.h1[Installation] | content' doc.md

# Generate table of contents
treemd -q '.h[] | "  " * (.level - 1) + "- " + .text' doc.md

# Count headings by level
treemd -q '.h | levels' doc.md
```

### Advanced Queries

```bash
# Code blocks > 20 lines under "Examples"
treemd -q '.h1[Examples] >> .code | select(.text | lines > 20)' doc.md

# All images with alt text as JSON
treemd -q '.img | {alt: .alt, src: .src}' --query-output json doc.md

# Find TODOs in code comments
treemd -q '.code | select(contains("TODO"))' doc.md

# Links grouped by type
treemd -q '.link | group_by(.type)' doc.md

# Heading hierarchy as nested JSON
treemd -q '[.h1[] | {
  title: .text,
  sections: [.children[] | {title: .text, subsections: [.children[].text]}]
}]' --query-output json doc.md
```

### Scripting Examples

```bash
# Extract all URLs for link checking
treemd -q '.link | url' doc.md | xargs -I{} curl -sI {} | grep "HTTP"

# Word count per section
treemd -q '.h1[] | {title: .text, words: (.content | words)}' doc.md

# Find potential broken anchor links
ANCHORS=$(treemd -q '.link[anchor] | url' doc.md)
HEADINGS=$(treemd -q '.h | text | slugify' doc.md)
for anchor in $ANCHORS; do
  echo "$HEADINGS" | grep -q "^${anchor#\#}$" || echo "Missing: $anchor"
done

# Compare structure of two documents
diff <(treemd -q '.h | text' a.md) <(treemd -q '.h | text' b.md)

# Generate sitemap JSON
treemd -q '[.h[] | {level: .level, text: .text, slug: (.text | slugify)}]' --query-output json doc.md
```

---

## Error Messages

An error shows the query with the part that failed underlined. Errors go to
stderr. As in jq, a query that does not parse exits `3` and one that fails
while running exits `5`, so neither is mistaken for `-e`'s `1` for no results.

```
$ treemd -q '.h2 | | text' doc.md
error: Expected expression, found '|'
  --> query
  |
1 | .h2 | | text
          ^  unexpected token
```

Errors found while running the query look the same. An unknown function may
add a "did you mean" line, and a query written over several lines shows the
line the error is on:

```
$ treemd -q '.h1 | .nme' doc.md
error: Property 'nme' not found on heading
  --> query
  |
1 | .h1 | .nme
          ^^^^  no such property

$ treemd -q '.h1 | conut' doc.md
error: Unknown function 'conut'
  --> query
  |
1 | .h1 | conut
          ^^^^^  unknown function
  |
  = help: did you mean 'count'?

$ treemd -q 'count(1)' doc.md
error: Function 'count' takes no arguments, got 1
  --> query
  |
1 | count(1)
    ^^^^^^^^  wrong argument count
```

A filter that matches nothing is **not** an error: it prints nothing and
exits `0`, as jq does. Pass `-e` to exit `1` instead when nothing matches:

```
$ treemd -q '.h1[Missing]' doc.md
$ echo $?
0
$ treemd -q '.h1[Missing]' -e doc.md
$ echo $?
1
```

---

## Grammar (EBNF)

The grammar the parser implements, loosest binding first.

```ebnf
query          = pipeline ( "," pipeline )* ;
pipeline       = hierarchy ( "|" hierarchy )* ;

(* ">" is the child operator only between two selectors, and greater-than
   otherwise, where it binds as a comparison. *)
hierarchy      = or_expr ( ( ">" | ">>" ) or_expr )* ;
or_expr        = and_expr ( "or" and_expr )* ;
and_expr       = equality ( "and" equality )* ;
equality       = comparison ( ( "==" | "!=" ) comparison )* ;
comparison     = alternative ( ( "<" | "<=" | ">" | ">=" ) alternative )* ;
alternative    = additive ( "//" additive )* ;
additive       = multiplicative ( ( "+" | "-" ) multiplicative )* ;
multiplicative = unary ( ( "*" | "/" | "%" ) unary )* ;
unary          = "not" equality              (* not (a == b) *)
               | "-" unary
               | "not"                       (* as a stage: negates its input *)
               | postfix ;
postfix        = primary ( "." ( identifier | string ) | index | "[" string "]" )* ;

primary        = "." identifier filter* index?   (* selector, or key/property *)
               | "." string                      (* key: ."my-key" *)
               | "."                             (* identity *)
               | "(" pipeline ( "," pipeline )* ")"   (* each in turn *)
               | object | array | conditional
               | string | number | "true" | "false" | "null"
               | identifier ( "(" args ")" )? ;   (* function, or property *)

filter         = "[" ( string | word | regex | bare ) "]" ;
regex          = "/" ? a regex, up to the "/" before the "]" ? "/" ;
bare           = ? any text up to the matching "]", right after a selector ? ;
index          = "[" ( integer | integer? ":" integer? )? "]" ;
args           = pipeline ( "," pipeline )* ;

object         = "{" ( pair ( "," pair )* )? "}" ;
pair           = key ( ":" pipeline )? ;         (* a key alone: its value *)
key            = identifier | string ;
array          = "[" ( pipeline ( "," pipeline )* )? "]" ;
conditional    = "if" pipeline "then" pipeline
                 ( "elif" pipeline "then" pipeline )*
                 ( "else" pipeline )? "end" ;

string         = '"' ( char | escape )* '"' | "'" ( char | escape )* "'" ;
escape         = "\" ( "n" | "r" | "t" | "\" | quote ) ;
number         = digit+ ( "." digit+ )? ( ( "e" | "E" ) ( "+" | "-" )? digit+ )? ;
integer        = "-"? digit+ ;
identifier     = ( letter | "_" ) ( letter | digit | "_" )* ;
word           = identifier | keyword ;
keyword        = "and" | "or" | "not" | "if" | "then" | "elif" | "else"
               | "end" | "true" | "false" | "null" ;
```

Element names for `primary` are `h`, `h1` to `h6`, `code`, `link`, `img`,
`table`, `list`, `blockquote`, `para`, `frontmatter` and the aliases listed
under [Element Selectors](#element-selectors). A `.name` that is none of
these is a property. A `-` directly before a digit is part of the number
where an operand is expected (`-3`, `[-1]`), and subtraction otherwise
(`5-3`).

### Limits

A query that goes past one of these fails with an error. None is close to
anything written by hand.

- Parentheses, brackets, braces, function arguments and `if` can nest 255
  deep, and a run of indexes (`[0][1]...`) counts as nesting.
- Binary operators and `elif` branches can follow one another about 4000
  times: the longest sum has 4096 terms. Pipes and top-level commas have
  no limit.
- Arrays and objects can nest 256 deep in a value.

Past the first two the error is `Expression nesting too deep`, and past the
third `Invalid operation: value nested more than 256 levels deep`.

---

## Not Implemented

- An interactive query REPL, and shell completion for query syntax
