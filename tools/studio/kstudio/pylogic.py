import ast
from dataclasses import dataclass, field

from .api import API, BUILTINS, DECORATORS, METHODS, parse_key

RUST_KEYWORDS = {
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match",
    "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof",
    "unsized", "virtual", "yield", "try", "gen", "union",
}
RESERVED = {"h", "scope", "args", "out", "item", "new", "init", "eval", "run", "get", "set", "value", "expr", "handler", "var", "o", "k"}

BINOPS = {
    ast.Add: "add", ast.Sub: "sub", ast.Mult: "mul", ast.Div: "div", ast.FloorDiv: "floordiv", ast.Mod: "rem", ast.Pow: "pow",
    ast.BitAnd: "bitand", ast.BitOr: "bitor", ast.BitXor: "bitxor", ast.LShift: "shl", ast.RShift: "shr",
}
CMPOPS = {ast.Eq: "eq", ast.NotEq: "ne", ast.Lt: "lt", ast.LtE: "le", ast.Gt: "gt", ast.GtE: "ge"}


class LogicError(Exception):
    def __init__(self, message, line=0, source="logic.py"):
        super().__init__(message)
        self.line = line
        self.source = source


def ident(name):
    out = []
    for ch in name:
        if ch.isascii() and (ch.isalnum() or ch == "_"):
            out.append(ch)
        else:
            out.append(f"_u{ord(ch):04x}")
    s = "".join(out)
    if s in RUST_KEYWORDS or s in RESERVED or s.startswith("__"):
        s = "py_" + s.lstrip("_")
    return s


def rust_escape(s):
    out = ['"']
    for ch in s:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\t":
            out.append("\\t")
        elif ch == "\r":
            out.append("\\r")
        elif ord(ch) < 32:
            out.append(f"\\u{{{ord(ch):x}}}")
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


@dataclass
class Function:
    name: str
    rust: str
    params: list
    defaults: list
    node: ast.FunctionDef
    locals: set = field(default_factory=set)
    globals_decl: set = field(default_factory=set)


@dataclass
class Scope:
    kind: str
    function: Function | None = None
    loop_vars: list = field(default_factory=list)
    comp: list = field(default_factory=list)


class Program:
    def __init__(self, source):
        self.source = source
        self.globals = []
        self.global_lines = {}
        self.functions = {}
        self.init_body = []
        self.events = {"start": None, "windows": None, "super_key": None, "timers": [], "binds": []}
        self.handlers = []
        self.exprs = []
        self.analyse()

    def error(self, node, message):
        raise LogicError(message, getattr(node, "lineno", 0))

    def analyse(self):
        try:
            tree = ast.parse(self.source, "logic.py")
        except SyntaxError as e:
            raise LogicError(f"błąd składni: {e.msg}", e.lineno or 0)
        for stmt in tree.body:
            if isinstance(stmt, ast.ImportFrom):
                if stmt.module != "kosix":
                    self.error(stmt, "dozwolony jest tylko import z modułu kosix")
                continue
            if isinstance(stmt, ast.Import):
                self.error(stmt, "dozwolone jest tylko: from kosix import *")
            if isinstance(stmt, ast.FunctionDef):
                if stmt.name in self.functions:
                    self.error(stmt, f"funkcja {stmt.name} jest zdefiniowana dwa razy")
                if stmt.name in API or stmt.name in BUILTINS:
                    self.error(stmt, f"nazwa {stmt.name} jest zajęta przez wbudowaną funkcję")
                a = stmt.args
                if a.vararg or a.kwarg or a.kwonlyargs or a.posonlyargs:
                    self.error(stmt, "obsługiwane są tylko zwykłe parametry")
                params = [p.arg for p in a.args]
                defaults = [None] * (len(params) - len(a.defaults)) + list(a.defaults)
                fn = Function(stmt.name, ident(stmt.name), params, defaults, stmt)
                self.functions[stmt.name] = fn
                continue
            if isinstance(stmt, ast.ClassDef):
                self.error(stmt, "klasy nie są obsługiwane")
            if isinstance(stmt, ast.Expr) and isinstance(stmt.value, ast.Constant) and isinstance(stmt.value.value, str):
                continue
            for name in assigned_names([stmt]):
                self.add_global(name, stmt)
            self.init_body.append(stmt)
        for fn in self.functions.values():
            self.prepare_function(fn)
            self.register_events(fn)

    def add_global(self, name, node):
        if name in self.functions:
            self.error(node, f"{name} jest już funkcją")
        if name not in self.global_lines:
            self.globals.append(name)
            self.global_lines[name] = getattr(node, "lineno", 0)

    def prepare_function(self, fn):
        for n in ast.walk(fn.node):
            if isinstance(n, ast.Global):
                for name in n.names:
                    if name not in self.global_lines:
                        self.error(n, f"zmienna globalna {name} musi mieć wartość początkową na poziomie modułu")
                    fn.globals_decl.add(name)
            if isinstance(n, (ast.FunctionDef, ast.Lambda, ast.AsyncFunctionDef)) and n is not fn.node:
                self.error(n, "zagnieżdżone funkcje i lambdy nie są obsługiwane")
        fn.locals = (assigned_names(fn.node.body) | set(fn.params)) - fn.globals_decl

    def register_events(self, fn):
        for d in fn.node.decorator_list:
            name = d.func.id if isinstance(d, ast.Call) and isinstance(d.func, ast.Name) else d.id if isinstance(d, ast.Name) else None
            if name not in DECORATORS:
                self.error(d, f"nieznany dekorator (dostępne: {', '.join('@' + k for k in DECORATORS)})")
            required = sum(1 for x in fn.defaults if x is None)
            if required:
                self.error(fn.node, f"funkcja z dekoratorem @{name} nie może wymagać parametrów")
            handler = self.add_handler_call(fn)
            if name in ("on_start", "on_windows", "on_super"):
                key = {"on_start": "start", "on_windows": "windows", "on_super": "super_key"}[name]
                if self.events[key] is not None:
                    self.error(d, f"@{name} może być użyty tylko raz")
                self.events[key] = handler
            else:
                if not isinstance(d, ast.Call) or len(d.args) != 1 or not isinstance(d.args[0], ast.Constant):
                    self.error(d, f"@{name} wymaga jednego stałego argumentu")
                arg = d.args[0].value
                if name == "every":
                    if not isinstance(arg, int) or arg < 16:
                        self.error(d, "@every wymaga liczby milisekund ≥ 16")
                    self.events["timers"].append((arg, handler))
                else:
                    try:
                        mods, usage = parse_key(str(arg))
                    except ValueError as e:
                        self.error(d, str(e))
                    self.events["binds"].append((mods, usage, handler, str(arg)))

    def add_handler_call(self, fn):
        args = [self.default_arg(fn, i) for i in range(len(fn.params))]
        body = f"self.{fn.rust}({', '.join(['h'] + args)});"
        self.handlers.append(("call", body, fn.name))
        return len(self.handlers) - 1

    def default_arg(self, fn, i):
        default = fn.defaults[i]
        return Translator(self, Scope("init")).expr(default)

    def add_markup_handler(self, code, loop_vars, line):
        try:
            tree = ast.parse(code.strip(), "markup")
        except SyntaxError as e:
            raise LogicError(f"błąd składni w obsłudze zdarzenia: {e.msg}", line, "desktop.html")
        for n in ast.walk(tree):
            if isinstance(n, (ast.Return, ast.FunctionDef, ast.Global)):
                raise LogicError("w atrybucie zdarzenia nie można używać return/def/global", line, "desktop.html")
        t = Translator(self, Scope("markup", loop_vars=list(loop_vars)), source="desktop.html", line=line)
        body = t.block(tree.body, 3)
        self.handlers.append(("markup", body, code.strip()))
        return len(self.handlers) - 1

    def add_expr(self, code, loop_vars, line):
        try:
            tree = ast.parse(code.strip(), "markup", mode="eval")
        except SyntaxError as e:
            raise LogicError(f"błąd składni w wyrażeniu {code!r}: {e.msg}", line, "desktop.html")
        t = Translator(self, Scope("markup", loop_vars=list(loop_vars)), source="desktop.html", line=line)
        self.exprs.append((t.expr(tree.body), code.strip()))
        return len(self.exprs) - 1

    def var_index(self, name, line):
        if name not in self.global_lines:
            raise LogicError(f"bind=\"{name}\": zmienna musi być zdefiniowana w logic.py", line, "desktop.html")
        return self.globals.index(name)

    def rust(self):
        lines = [
            "#![allow(unused_mut, unused_variables, unused_assignments, unreachable_code, unused_parens, non_snake_case, clippy::all)]",
            "",
            "use sys_studio::prelude::*;",
            "",
            "pub struct Logic {",
        ]
        for g in self.globals:
            lines.append(f"    pub {ident(g)}: Value,")
        lines.append("}")
        lines.append("")
        lines.append("impl Logic {")
        lines.append("    pub fn new() -> Logic {")
        fields = ", ".join(f"{ident(g)}: Value::None" for g in self.globals)
        lines.append(f"        Logic {{ {fields} }}" if fields else "        Logic {}")
        lines.append("    }")
        for fn in self.functions.values():
            lines.append("")
            lines.extend(Translator(self, Scope("function", fn)).function(fn))
        lines.append("}")
        lines.append("")
        lines.append("impl Script for Logic {")
        lines.append("    fn init(&mut self, h: &mut Host) {")
        lines.append(Translator(self, Scope("init")).block(self.init_body, 2))
        lines.append("    }")
        lines.append("")
        lines.append("    fn eval(&mut self, expr: ExprId, h: &mut Host, scope: &[Value]) -> Value {")
        lines.append("        match expr {")
        for i, (code, src) in enumerate(self.exprs):
            lines.append(f"            {i} => {code},")
        lines.append("            _ => Value::None,")
        lines.append("        }")
        lines.append("    }")
        lines.append("")
        lines.append("    fn run(&mut self, handler: HandlerId, h: &mut Host, scope: &[Value]) {")
        lines.append("        match handler {")
        for i, (kind, body, src) in enumerate(self.handlers):
            if kind == "call":
                lines.append(f"            {i} => {{")
                lines.append(f"                {body}")
                lines.append("            }")
            else:
                lines.append(f"            {i} => {{")
                lines.append(body)
                lines.append("            }")
        lines.append("            _ => {}")
        lines.append("        }")
        lines.append("    }")
        lines.append("")
        lines.append("    fn get(&self, var: VarId) -> Value {")
        lines.append("        match var {")
        for i, g in enumerate(self.globals):
            lines.append(f"            {i} => self.{ident(g)}.clone(),")
        lines.append("            _ => Value::None,")
        lines.append("        }")
        lines.append("    }")
        lines.append("")
        lines.append("    fn set(&mut self, var: VarId, value: Value) {")
        lines.append("        match var {")
        for i, g in enumerate(self.globals):
            lines.append(f"            {i} => self.{ident(g)} = value,")
        lines.append("            _ => {}")
        lines.append("        }")
        lines.append("    }")
        lines.append("}")
        return "\n".join(lines) + "\n"


def assigned_names(body):
    names = set()

    def target(t):
        if isinstance(t, ast.Name):
            names.add(t.id)
        elif isinstance(t, (ast.Tuple, ast.List)):
            for e in t.elts:
                target(e)

    class Visitor(ast.NodeVisitor):
        def visit_Assign(self, n):
            for t in n.targets:
                target(t)
            self.generic_visit(n)

        def visit_AugAssign(self, n):
            target(n.target)
            self.generic_visit(n)

        def visit_AnnAssign(self, n):
            if n.value is not None:
                target(n.target)
            self.generic_visit(n)

        def visit_For(self, n):
            target(n.target)
            self.generic_visit(n)

        def visit_FunctionDef(self, n):
            pass

        def visit_ListComp(self, n):
            pass

        visit_DictComp = visit_ListComp
        visit_GeneratorExp = visit_ListComp
        visit_SetComp = visit_ListComp

    v = Visitor()
    for stmt in body:
        v.visit(stmt)
    return names


class Translator:
    def __init__(self, program, scope, source="logic.py", line=0):
        self.p = program
        self.scope = scope
        self.source = source
        self.line = line
        self.counter = 0

    def error(self, node, message):
        line = self.line or getattr(node, "lineno", 0)
        raise LogicError(message, line, self.source)

    def fresh(self, base):
        self.counter += 1
        return f"__{base}{self.counter}"

    def function(self, fn):
        params = ", ".join(f"mut {ident(p)}: Value" for p in fn.params)
        sig = f"    fn {fn.rust}(&mut self, h: &mut Host{', ' + params if params else ''}) -> Value {{"
        out = [sig]
        for name in sorted(fn.locals - set(fn.params)):
            out.append(f"        let mut {ident(name)} = Value::None;")
        out.append(self.block(fn.node.body, 2))
        out.append("        Value::None")
        out.append("    }")
        return out

    def is_local(self, name):
        return self.scope.kind == "function" and name in self.scope.function.locals

    def read_name(self, node, name):
        for comp in reversed(self.scope.comp):
            if name in comp:
                return f"{comp[name]}.clone()"
        if self.scope.kind == "markup" and name in self.scope.loop_vars:
            return f"scope[{self.scope.loop_vars.index(name)}].clone()"
        if self.is_local(name):
            return f"{ident(name)}.clone()"
        if name in self.p.global_lines:
            return f"self.{ident(name)}.clone()"
        if name in self.p.functions or name in API or name in BUILTINS:
            self.error(node, f"{name} jest funkcją — wywołaj ją: {name}()")
        if name in ("int", "str", "float", "bool", "list", "dict"):
            return f"Value::from({rust_escape(name)})"
        self.error(node, f"nieznana nazwa {name!r}")

    def write_target(self, node, name):
        if self.scope.kind == "markup" and name in self.scope.loop_vars:
            self.error(node, f"nie można przypisać do zmiennej pętli {name}")
        if self.is_local(name):
            return ident(name)
        if name in self.p.global_lines:
            return f"self.{ident(name)}"
        self.error(node, f"zmienna {name!r} nie istnieje — zdefiniuj ją na poziomie modułu w logic.py")

    def block(self, body, depth):
        lines = []
        for stmt in body:
            lines.extend(self.stmt(stmt, depth))
        return "\n".join(lines)

    def ind(self, depth):
        return "    " * depth

    def assign(self, target, value_code, depth, node):
        pad = self.ind(depth)
        if isinstance(target, ast.Name):
            return [f"{pad}{self.write_target(node, target.id)} = {value_code};"]
        if isinstance(target, ast.Subscript):
            if isinstance(target.slice, ast.Slice):
                self.error(node, "przypisanie do wycinka nie jest obsługiwane")
            o, k = self.expr(target.value), self.expr(target.slice)
            return [f"{pad}{{ let __o = {o}; let __k = {k}; __o.set_index(&__k, {value_code}); }}"]
        if isinstance(target, (ast.Tuple, ast.List)):
            tmp = self.fresh("tuple")
            lines = [f"{pad}let {tmp} = {value_code};"]
            for i, elt in enumerate(target.elts):
                lines.extend(self.assign(elt, f"{tmp}.index(&Value::Int({i}))", depth, node))
            return lines
        self.error(node, "nieobsługiwany cel przypisania")

    def stmt(self, s, depth):
        pad = self.ind(depth)
        if isinstance(s, ast.Expr):
            if isinstance(s.value, ast.Constant) and isinstance(s.value.value, str):
                return []
            return [f"{pad}let _ = {self.expr(s.value)};"]
        if isinstance(s, ast.Assign):
            if len(s.targets) == 1:
                return self.assign(s.targets[0], self.expr(s.value), depth, s)
            tmp = self.fresh("value")
            lines = [f"{pad}let {tmp} = {self.expr(s.value)};"]
            for t in s.targets:
                lines.extend(self.assign(t, f"{tmp}.clone()", depth, s))
            return lines
        if isinstance(s, ast.AnnAssign):
            if s.value is None:
                return []
            return self.assign(s.target, self.expr(s.value), depth, s)
        if isinstance(s, ast.AugAssign):
            op = BINOPS.get(type(s.op))
            if op is None:
                self.error(s, "nieobsługiwany operator")
            if op == "add":
                op = "iadd"
            if isinstance(s.target, ast.Name):
                current = self.read_name(s, s.target.id)
                return self.assign(s.target, f"{current}.{op}(&{self.expr(s.value)})", depth, s)
            if isinstance(s.target, ast.Subscript):
                o, k = self.expr(s.target.value), self.expr(s.target.slice)
                return [f"{pad}{{ let __o = {o}; let __k = {k}; let __v = __o.index(&__k).{op}(&{self.expr(s.value)}); __o.set_index(&__k, __v); }}"]
            self.error(s, "nieobsługiwany cel przypisania")
        if isinstance(s, ast.If):
            lines = [f"{pad}if {self.expr(s.test)}.truthy() {{", self.block(s.body, depth + 1)]
            orelse = s.orelse
            while len(orelse) == 1 and isinstance(orelse[0], ast.If):
                e = orelse[0]
                lines.append(f"{pad}}} else if {self.expr(e.test)}.truthy() {{")
                lines.append(self.block(e.body, depth + 1))
                orelse = e.orelse
            if orelse:
                lines.append(f"{pad}}} else {{")
                lines.append(self.block(orelse, depth + 1))
            lines.append(f"{pad}}}")
            return [l for l in lines if l]
        if isinstance(s, ast.While):
            if s.orelse:
                self.error(s, "while ... else nie jest obsługiwane")
            return [f"{pad}while {self.expr(s.test)}.truthy() {{", self.block(s.body, depth + 1), f"{pad}}}"]
        if isinstance(s, ast.For):
            if s.orelse:
                self.error(s, "for ... else nie jest obsługiwane")
            item = self.fresh("item")
            lines = [f"{pad}for {item} in {self.expr(s.iter)}.iter() {{"]
            lines.extend(self.assign(s.target, item, depth + 1, s))
            lines.append(self.block(s.body, depth + 1))
            lines.append(f"{pad}}}")
            return [l for l in lines if l]
        if isinstance(s, ast.Break):
            return [f"{pad}break;"]
        if isinstance(s, ast.Continue):
            return [f"{pad}continue;"]
        if isinstance(s, ast.Pass):
            return []
        if isinstance(s, ast.Global):
            return []
        if isinstance(s, ast.Return):
            if self.scope.kind != "function":
                self.error(s, "return poza funkcją")
            value = self.expr(s.value) if s.value is not None else "Value::None"
            return [f"{pad}return {value};"]
        names = {ast.Try: "try/except", ast.With: "with", ast.Raise: "raise", ast.Assert: "assert", ast.Delete: "del",
                 ast.ClassDef: "class", ast.Import: "import", ast.ImportFrom: "import", ast.Nonlocal: "nonlocal"}
        self.error(s, f"instrukcja {names.get(type(s), type(s).__name__)} nie jest obsługiwana")

    def args(self, node, params, call):
        names = [p.split("=")[0].lstrip("*") for p in params]
        variadic = any(p.startswith("*") for p in params)
        values = [self.expr(a) for a in call.args]
        if any(isinstance(a, ast.Starred) for a in call.args):
            self.error(call, "*args w wywołaniu nie jest obsługiwane")
        if variadic and call.keywords:
            self.error(call, "ta funkcja nie przyjmuje argumentów nazwanych")
        if not variadic:
            if len(values) > len(names):
                self.error(call, f"za dużo argumentów (maks. {len(names)})")
            slots = values + [None] * (len(names) - len(values))
            for kw in call.keywords:
                if kw.arg not in names:
                    self.error(call, f"nieznany argument {kw.arg!r}")
                i = names.index(kw.arg)
                if slots[i] is not None:
                    self.error(call, f"argument {kw.arg!r} podany dwa razy")
                slots[i] = self.expr(kw.value)
            while slots and slots[-1] is None:
                slots.pop()
            for i, v in enumerate(slots):
                if v is None:
                    default = params[i].split("=", 1)
                    if len(default) == 1:
                        self.error(call, f"brak argumentu {names[i]!r}")
                    slots[i] = self.expr(ast.parse(default[1], mode="eval").body)
            required = sum(1 for p in params if "=" not in p)
            if len(slots) < required:
                self.error(call, f"brak argumentu {names[len(slots)]!r}")
            return slots
        required = sum(1 for p in params if "=" not in p and not p.startswith("*"))
        if len(values) < required:
            self.error(call, f"brak argumentu {names[len(values)]!r}")
        return values

    def call(self, n):
        f = n.func
        if isinstance(f, ast.Attribute):
            if f.attr not in METHODS:
                self.error(n, f"metoda .{f.attr}() nie jest obsługiwana")
            if n.keywords:
                if f.attr == "sort" and len(n.keywords) == 1 and n.keywords[0].arg == "reverse":
                    values = [self.expr(n.keywords[0].value)]
                else:
                    self.error(n, "argumenty nazwane w metodach nie są obsługiwane")
            else:
                values = [self.expr(a) for a in n.args]
            return f"{{ let __o = {self.expr(f.value)}; let __args = [{', '.join(values)}]; __o.method({rust_escape(f.attr)}, &__args) }}"
        if not isinstance(f, ast.Name):
            self.error(n, "można wywoływać tylko funkcje po nazwie")
        name = f.id
        if name in self.p.functions:
            fn = self.p.functions[name]
            params = [p if d is None else f"{p}={ast.unparse(d)}" for p, d in zip(fn.params, fn.defaults)]
            values = self.args(n, params, n)
            values += [self.expr(fn.defaults[i]) for i in range(len(values), len(fn.params))]
            temps = [f"let __a{i} = {v};" for i, v in enumerate(values)]
            call_args = ", ".join(["h"] + [f"__a{i}" for i in range(len(values))])
            return f"{{ {' '.join(temps)} self.{fn.rust}({call_args}) }}" if temps else f"self.{fn.rust}(h)"
        if name in API:
            values = self.args(n, API[name].params, n)
            return f"{{ let __args = [{', '.join(values)}]; api::{name}(h, &__args) }}"
        if name in BUILTINS:
            if name == "isinstance" and len(n.args) == 2 and isinstance(n.args[1], ast.Name):
                return f"builtins::isinstance(&[{self.expr(n.args[0])}, Value::from({rust_escape(n.args[1].id)})])"
            values = self.args(n, BUILTINS[name], n)
            if name in ("sum", "sorted", "any", "all", "list", "enumerate", "reversed", "min", "max") and n.args and isinstance(n.args[0], ast.GeneratorExp):
                values[0] = self.comprehension(n.args[0], "list")
            return f"builtins::{name}(&[{', '.join(values)}])"
        self.error(n, f"nieznana funkcja {name!r}")

    def comprehension(self, n, kind):
        comp_scope = {}
        self.scope.comp.append(comp_scope)
        out = self.fresh("out")
        head = []
        tail = []
        for gen in n.generators:
            if gen.is_async:
                self.error(n, "async nie jest obsługiwane")
            item = self.fresh("item")
            iterable = self.expr(gen.iter)
            head.append(f"for {item} in {iterable}.iter() {{")
            head.extend(self.bind_comp(gen.target, item, comp_scope, n))
            for cond in gen.ifs:
                head.append(f"if !{self.expr(cond)}.truthy() {{ continue; }}")
            tail.append("}")
        if kind == "dict":
            push = f"{out}.push(({self.expr(n.key)}, {self.expr(n.value)}));"
        else:
            push = f"{out}.push({self.expr(n.elt)});"
        self.scope.comp.pop()
        build = "Value::dict" if kind == "dict" else "Value::list"
        return f"{{ let mut {out} = Vec::new(); {' '.join(head)} {push} {' '.join(tail)} {build}({out}) }}"

    def bind_comp(self, target, item, comp_scope, node):
        if isinstance(target, ast.Name):
            rust = self.fresh(ident(target.id) + "_")
            comp_scope[target.id] = rust
            return [f"let {rust} = {item}.clone();"]
        if isinstance(target, (ast.Tuple, ast.List)):
            lines = []
            for i, elt in enumerate(target.elts):
                sub = self.fresh("part")
                lines.append(f"let {sub} = {item}.index(&Value::Int({i}));")
                lines.extend(self.bind_comp(elt, sub, comp_scope, node))
            return lines
        self.error(node, "nieobsługiwany cel w wyrażeniu listowym")

    def expr(self, n):
        if isinstance(n, ast.Constant):
            v = n.value
            if v is None:
                return "Value::None"
            if isinstance(v, bool):
                return f"Value::Bool({'true' if v else 'false'})"
            if isinstance(v, int):
                if not -(2 ** 63) <= v < 2 ** 63:
                    self.error(n, "liczba poza zakresem 64 bitów")
                return f"Value::Int({v})"
            if isinstance(v, float):
                text = repr(v)
                if "e" not in text and "." not in text and "inf" not in text and "nan" not in text:
                    text += ".0"
                if text in ("inf", "-inf", "nan"):
                    text = {"inf": "f64::INFINITY", "-inf": "f64::NEG_INFINITY", "nan": "f64::NAN"}[text]
                return f"Value::Float({text})"
            if isinstance(v, str):
                return f"Value::from({rust_escape(v)})"
            self.error(n, "nieobsługiwana stała")
        if isinstance(n, ast.Name):
            return self.read_name(n, n.id)
        if isinstance(n, ast.BinOp):
            op = BINOPS.get(type(n.op))
            if op is None:
                self.error(n, "nieobsługiwany operator")
            return f"{self.expr(n.left)}.{op}(&{self.expr(n.right)})"
        if isinstance(n, ast.UnaryOp):
            v = self.expr(n.operand)
            if isinstance(n.op, ast.Not):
                return f"{v}.not()"
            if isinstance(n.op, ast.USub):
                return f"{v}.neg()"
            if isinstance(n.op, ast.UAdd):
                return v
            self.error(n, "operator ~ nie jest obsługiwany")
        if isinstance(n, ast.BoolOp):
            values = [self.expr(v) for v in n.values]
            code = values[-1]
            for v in reversed(values[:-1]):
                tmp = self.fresh("b")
                if isinstance(n.op, ast.And):
                    code = f"{{ let {tmp} = {v}; if {tmp}.truthy() {{ {code} }} else {{ {tmp} }} }}"
                else:
                    code = f"{{ let {tmp} = {v}; if {tmp}.truthy() {{ {tmp} }} else {{ {code} }} }}"
            return code
        if isinstance(n, ast.Compare):
            operands = [n.left] + n.comparators
            temps = [self.fresh("c") for _ in operands]
            lets = " ".join(f"let {t} = {self.expr(o)};" for t, o in zip(temps, operands))
            checks = []
            for i, op in enumerate(n.ops):
                a, b = temps[i], temps[i + 1]
                if type(op) in CMPOPS:
                    checks.append(f"{a}.{CMPOPS[type(op)]}(&{b})")
                elif isinstance(op, ast.In):
                    checks.append(f"{b}.contains(&{a})")
                elif isinstance(op, ast.NotIn):
                    checks.append(f"!{b}.contains(&{a})")
                elif isinstance(op, ast.Is):
                    checks.append(f"{a}.eq(&{b})")
                elif isinstance(op, ast.IsNot):
                    checks.append(f"!{a}.eq(&{b})")
            return f"{{ {lets} Value::Bool({' && '.join(checks)}) }}"
        if isinstance(n, ast.IfExp):
            return f"if {self.expr(n.test)}.truthy() {{ {self.expr(n.body)} }} else {{ {self.expr(n.orelse)} }}"
        if isinstance(n, ast.Call):
            return self.call(n)
        if isinstance(n, ast.Subscript):
            o = self.expr(n.value)
            if isinstance(n.slice, ast.Slice):
                if n.slice.step is not None:
                    self.error(n, "krok w wycinku nie jest obsługiwany")
                lo = self.expr(n.slice.lower) if n.slice.lower is not None else "Value::None"
                hi = self.expr(n.slice.upper) if n.slice.upper is not None else "Value::None"
                return f"{o}.slice(&{lo}, &{hi})"
            return f"{o}.index(&{self.expr(n.slice)})"
        if isinstance(n, (ast.List, ast.Tuple)):
            if any(isinstance(e, ast.Starred) for e in n.elts):
                self.error(n, "rozpakowanie * nie jest obsługiwane")
            return f"Value::list(vec![{', '.join(self.expr(e) for e in n.elts)}])"
        if isinstance(n, ast.Dict):
            if any(k is None for k in n.keys):
                self.error(n, "rozpakowanie ** nie jest obsługiwane")
            pairs = ", ".join(f"({self.expr(k)}, {self.expr(v)})" for k, v in zip(n.keys, n.values))
            return f"Value::dict(vec![{pairs}])"
        if isinstance(n, ast.JoinedStr):
            parts = []
            for v in n.values:
                if isinstance(v, ast.Constant):
                    parts.append(f"__s.push_str({rust_escape(v.value)});")
                else:
                    spec = "".join(c.value for c in v.format_spec.values if isinstance(c, ast.Constant)) if v.format_spec else ""
                    inner = self.expr(v.value)
                    if v.conversion == ord("r"):
                        parts.append(f"__s.push_str(&{inner}.repr());")
                    else:
                        parts.append(f"__s.push_str(&{inner}.format({rust_escape(spec)}));")
            return f"{{ let mut __s = String::new(); {' '.join(parts)} Value::from(__s) }}"
        if isinstance(n, (ast.ListComp, ast.GeneratorExp)):
            return self.comprehension(n, "list")
        if isinstance(n, ast.DictComp):
            return self.comprehension(n, "dict")
        if isinstance(n, ast.Attribute):
            self.error(n, f"atrybut .{n.attr} nie jest obsługiwany (użyj słownika: x['{n.attr}'])")
        if isinstance(n, ast.Lambda):
            self.error(n, "lambdy nie są obsługiwane")
        if isinstance(n, ast.NamedExpr):
            self.error(n, "operator := nie jest obsługiwany")
        if isinstance(n, (ast.Set, ast.SetComp)):
            self.error(n, "zbiory nie są obsługiwane — użyj listy")
        self.error(n, f"wyrażenie {type(n).__name__} nie jest obsługiwane")
