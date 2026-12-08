; Supplement Entanglement's existing web.scm + typescript.scm.
; Frontmatter and expressions are already native TS syntax: NEVER inject them
; again or capture component tags as synthetic branches/loops.
(html_comment) @comment

(frontmatter) @astro.frontmatter

(jsx_opening_element name: (tag_name) @astro.component.reference
  (#match? @astro.component.reference "^[A-Z]|\\.")
  (#not-eq? @astro.component.reference "Fragment"))
(jsx_self_closing_element name: (tag_name) @astro.component.reference
  (#match? @astro.component.reference "^[A-Z]|\\.")
  (#not-eq? @astro.component.reference "Fragment"))
