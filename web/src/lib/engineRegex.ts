// Rust `regex` → JS `RegExp` 的等价翻译：分类正则由引擎执行，前端只做同口径预览与校验。
// 引擎侧判无效的构造（环视 / 反向引用）这里同样返回 null；`\w` `\b` `\d` 按 Unicode 还原。

// Rust regex 的 `\b` 是 Unicode 感知的（`\w` 含 CJK 等字母），JS 的 `\b` 只认 ASCII。
// 直接照抄 `\b` 会让「番名 - 02话」这类标题在两端分叉（JS 认边界、Rust 不认），
// 故用前后瞻手工还原 Rust `\w` 的定义。
const WORD_CHAR = '[\\p{Alphabetic}\\p{M}\\p{Nd}\\p{Pc}\\p{Join_Control}]'

// 用户正则：引擎用 Rust `regex`（`(?i)` 前缀、Unicode 感知、无环视/反向引用），
// 预览用 JS RegExp。这里把 Rust 语义翻译过去：Rust 会编译失败的构造（环视、反向
// 引用）同样判无效；`\w` `\b` `\d` 按 Unicode 还原；`(?P<name>` 改写为 JS 命名组；
// 开头的 `(?ims-)` 标志组折算进 RegExp flags。返回 null = 引擎同样会编译失败
// （或无法在 JS 中等价表达），调用方按「非法正则放行」处理。
const WORD_INNER = '\\p{Alphabetic}\\p{M}\\p{Nd}\\p{Pc}\\p{Join_Control}'
const WORD_BOUNDARY = `(?:(?<=${WORD_CHAR})(?!${WORD_CHAR})|(?<!${WORD_CHAR})(?=${WORD_CHAR}))`
const NOT_WORD_BOUNDARY = `(?:(?<=${WORD_CHAR})(?=${WORD_CHAR})|(?<!${WORD_CHAR})(?!${WORD_CHAR}))`
// Rust 的 `\p{X}` 依次按二元属性 / 通用类别 / 脚本解析；JS u 模式不认裸脚本名，
// 故先试原名，再试 `Script=X`；都不合法即 Rust 同样会拒绝。
function resolveUnicodeProperty(name: string): string | null {
  const trimmed = name.trim()
  if (trimmed === '') return null
  const titled = trimmed.charAt(0).toUpperCase() + trimmed.slice(1).toLowerCase()
  for (const candidate of [trimmed, `Script=${trimmed}`, `Script=${titled}`]) {
    try {
      new RegExp(`\\p{${candidate}}`, 'u')
      return candidate
    } catch {
      // 换下一个候选
    }
  }
  return null
}


export function compileEngineRegex(source: string): RegExp | null {
  const flags = new Set(['i', 'u'])
  let i = 0
  const lead = /^\(\?([a-zA-Z-]+)\)/.exec(source)
  if (lead) {
    let on = true
    for (const c of lead[1]) {
      if (c === '-') on = false
      else if (c === 'i' || c === 's' || c === 'm') {
        if (on) flags.add(c)
        else flags.delete(c)
      } else return null
    }
    i = lead[0].length
  }
  let out = ''
  let inClass = false
  while (i < source.length) {
    const ch = source[i]
    if (ch === '\\') {
      const next = source[i + 1]
      if (next === undefined) return null
      i += 2
      if (!inClass && ((next >= '1' && next <= '9') || (next === 'k' && source[i] === '<'))) return null
      if (next === 'p' || next === 'P') {
        let name: string
        if (source[i] === '{') {
          const end = source.indexOf('}', i)
          if (end < 0) return null
          name = source.slice(i + 1, end)
          i = end + 1
        } else if (source[i] !== undefined) {
          name = source[i]
          i += 1
        } else return null
        const resolved = resolveUnicodeProperty(name)
        if (resolved === null) return null
        out += `\\${next}{${resolved}}`
        continue
      }
      if (next === 'b' && !inClass) out += WORD_BOUNDARY
      else if (next === 'B' && !inClass) out += NOT_WORD_BOUNDARY
      else if (next === 'w') out += inClass ? WORD_INNER : `[${WORD_INNER}]`
      else if (next === 'W' && !inClass) out += `[^${WORD_INNER}]`
      else if (next === 'd') out += '\\p{Nd}'
      else if (next === 'D') out += '\\P{Nd}'
      else out += ch + next
      continue
    }
    if (inClass) {
      if (ch === ']') inClass = false
      out += ch
      i += 1
      continue
    }
    if (ch === '[') {
      inClass = true
      out += ch
      i += 1
      continue
    }
    if (ch === '(' && source[i + 1] === '?') {
      const rest = source.slice(i + 2, i + 4)
      if (rest[0] === '=' || rest[0] === '!' || rest === '<=' || rest === '<!') return null
      if (rest[0] === 'P' && rest[1] === '<') {
        out += '(?<'
        i += 4
        continue
      }
      // 非开头的内联标志（`(?i)` / `(?i:`）无法在 JS 中等价表达。
      if (/^[a-zA-Z-]$/.test(rest[0] ?? '')) return null
    }
    out += ch
    i += 1
  }
  try {
    return new RegExp(out, [...flags].join(''))
  } catch {
    return null
  }
}

