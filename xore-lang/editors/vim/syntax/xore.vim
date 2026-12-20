" Podświetlanie składni xore.
if exists('b:current_syntax')
  finish
endif

" ---------- słowa kluczowe ----------
syntax keyword xoreInclude      use import crate as
syntax keyword xoreStorage      let mut own const
syntax keyword xoreKeyword      fn type struct enum trait impl nextgroup=xoreTypeName,xoreFuncName skipwhite
syntax keyword xoreModifier     public private pure inline async await extern
syntax keyword xoreContract     where requires ensures
syntax keyword xoreConditional  if elif else match
syntax keyword xoreRepeat       for in while
syntax keyword xoreFlow         break continue return fail catch
syntax keyword xoreOperatorWord and or not
syntax keyword xoreBoolean      true false
syntax keyword xoreConstant     some none
syntax keyword xoreSelf         self Self
syntax keyword xoreBuiltinType  i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str unit
syntax keyword xoreBuiltin      print

" nazwa po `fn` i nazwa typu po `struct`/`enum`/`type`/`trait`
syntax match xoreFuncName '\h\w*' contained
syntax match xoreTypeName '\u\w*' contained
" wywołanie funkcji: `nazwa(`
syntax match xoreFuncCall '\<\l\w*\ze\s*('
" typy i warianty: nazwy z wielkiej litery
syntax match xoreType '\<\u\w*\>'
" stałe: SAME_WIELKIE_LITERY
syntax match xoreConstName '\<\u[A-Z0-9_]\+\>'
" ścieżki modułów: `std::io`
syntax match xorePath '\<\h\w*\ze::'

" ---------- dyrektywy ----------
syntax match xoreDirective '#\h\w*'
syntax region xoreHeaderPath start='<"' end='">' oneline

" ---------- liczby ----------
syntax match xoreNumber '\<0x[0-9A-Fa-f_]\+\>'
syntax match xoreNumber '\<0b[01_]\+\>'
syntax match xoreNumber '\<0o[0-7_]\+\>'
syntax match xoreNumber '\<\d[0-9_]*\>'
syntax match xoreFloat  '\<\d[0-9_]*\.\d[0-9_]*\%([eE][+-]\=\d\+\)\=\>'
syntax match xoreFloat  '\<\d[0-9_]*[eE][+-]\=\d\+\>'

" ---------- napisy i znaki ----------
syntax match xoreEscape '\\[ntr0\\"'"'"'{}]' contained
syntax match xoreEscape '\\u{\x\+}' contained
syntax region xoreString start='"' skip='\\.' end='"' contains=xoreEscape,@Spell
" f"..." — wartości w {...} są zwykłym kodem
syntax region xoreFString matchgroup=xoreFStringDelim start='\<f"' skip='\\.' end='"' contains=xoreEscape,xoreInterpolation
syntax region xoreInterpolation matchgroup=xoreInterpolationDelim start='{' end='}' contained contains=TOP
syntax match xoreChar "'\%(\\u{\x\+}\|\\.\|[^\\']\)'" contains=xoreEscape

" ---------- operatory ----------
syntax match xoreOperator '|>\|??\|->\|=>\|\.\.=\|\.\.\|::\|\*\*\|[-+*/%=<>!&|^~?]'

" ---------- komentarze ----------
syntax keyword xoreTodo TODO FIXME XXX NOTE contained
syntax region xoreComment start='//' end='$' contains=xoreTodo,@Spell
syntax region xoreBlockComment start='/\*' end='\*/' contains=xoreBlockComment,xoreTodo,@Spell

" ---------- kolory ----------
highlight default link xoreInclude            Include
highlight default link xoreStorage            StorageClass
highlight default link xoreKeyword            Keyword
highlight default link xoreModifier           StorageClass
highlight default link xoreContract           Keyword
highlight default link xoreConditional        Conditional
highlight default link xoreRepeat             Repeat
highlight default link xoreFlow               Statement
highlight default link xoreOperatorWord       Operator
highlight default link xoreBoolean            Boolean
highlight default link xoreConstant           Constant
highlight default link xoreSelf               Special
highlight default link xoreBuiltinType        Type
highlight default link xoreBuiltin            Function
highlight default link xoreFuncName           Function
highlight default link xoreFuncCall           Function
highlight default link xoreTypeName           Type
highlight default link xoreType               Type
highlight default link xoreConstName          Constant
highlight default link xorePath               Include
highlight default link xoreDirective          PreProc
highlight default link xoreHeaderPath         String
highlight default link xoreNumber             Number
highlight default link xoreFloat              Float
highlight default link xoreString             String
highlight default link xoreFString            String
highlight default link xoreFStringDelim       String
highlight default link xoreInterpolationDelim Special
highlight default link xoreEscape             SpecialChar
highlight default link xoreChar               Character
highlight default link xoreOperator           Operator
highlight default link xoreTodo               Todo
highlight default link xoreComment            Comment
highlight default link xoreBlockComment       Comment

let b:current_syntax = 'xore'
