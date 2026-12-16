# Markdown Quick Reference

Practical cheat sheet covering headings, lists, tables, code blocks, and links. Each section shows the raw Markdown syntax followed by its rendered preview.

---

## 1. Headings

### Syntax

```markdown
# Main Title (H1)
## Subtitle (H2)
### Section (H3)
#### Subsection (H4)
```

### Preview

# Main Title (H1)
## Subtitle (H2)
### Section (H3)
#### Subsection (H4)

---

## 2. Lists

### Syntax

```markdown
- Item A
- Item B
  - Nested item B.1

1. First step
2. Second step

- [x] Completed task
- [ ] Pending task
```

### Preview

- Item A
- Item B
  - Nested item B.1

1. First step
2. Second step

- [x] Completed task
- [ ] Pending task

---

## 3. Tables

Use `|` for columns and `---` for the header separator. Add `:` to control alignment (`:---` left, `:---:` center, `---:` right).

### Syntax

```markdown
| Name | Role | Active |
| :--- | :---: | ---: |
| Ana | Admin | Yes |
| Luis | Patient | No |
```

### Preview

| Name | Role | Active |
| :--- | :---: | ---: |
| Ana | Admin | Yes |
| Luis | Patient | No |

---

## 4. Code Blocks

Use single backticks `` ` `` for inline code and triple backticks ```` ``` ```` with a language identifier for fenced code blocks.

### Syntax

````markdown
Run `git status` to inspect pending changes.

```ruby
def greet(name)
  "Hello, #{name}!"
end
```
````

### Preview

Run `git status` to inspect pending changes.

```ruby
def greet(name)
  "Hello, #{name}!"
end
```

---

## 5. Links

### Syntax

```markdown
[Markdown Guide](https://www.markdownguide.org)
[Jump to Tables](#3-tables)
```

### Preview

[Markdown Guide](https://www.markdownguide.org)  
[Jump to Tables](#3-tables)
