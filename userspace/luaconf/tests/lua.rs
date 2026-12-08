use luaconf::{Lua, Value};

fn run(src: &str) -> Lua {
    let mut lua = Lua::new();
    if let Err(e) = lua.exec(src) {
        panic!("lua error: {e}");
    }
    lua
}

fn num(lua: &Lua, name: &str) -> f64 {
    lua.global(name).as_num().unwrap_or_else(|| panic!("{name} is not a number"))
}

#[test]
fn arithmetic_and_precedence() {
    let lua = run("a = 1 + 2 * 3 ^ 2 b = -2 ^ 2 c = 7 // 2 d = -7 % 3 e = (1 + 2) * 3");
    assert_eq!(num(&lua, "a"), 19.0);
    assert_eq!(num(&lua, "b"), -4.0);
    assert_eq!(num(&lua, "c"), 3.0);
    assert_eq!(num(&lua, "d"), 2.0);
    assert_eq!(num(&lua, "e"), 9.0);
}

#[test]
fn comparisons() {
    let lua = run("a = 3 >= 3 b = 2 >= 3 c = 'a' < 'b' d = 1 ~= 1 e = 5 > 4");
    assert_eq!(lua.global("a").as_bool(), Some(true));
    assert_eq!(lua.global("b").as_bool(), Some(false));
    assert_eq!(lua.global("c").as_bool(), Some(true));
    assert_eq!(lua.global("d").as_bool(), Some(false));
    assert_eq!(lua.global("e").as_bool(), Some(true));
}

#[test]
fn tables_and_loops() {
    let lua = run(
        r#"
        local t = { 10, 20, 30, name = "loom", nested = { x = 1 } }
        sum = 0
        for i, v in ipairs(t) do sum = sum + v end
        keys = 0
        for k, v in pairs(t) do keys = keys + 1 end
        n = #t
        x = t.nested.x
        t[#t + 1] = 40
        n2 = #t
        "#,
    );
    assert_eq!(num(&lua, "sum"), 60.0);
    assert_eq!(num(&lua, "keys"), 5.0);
    assert_eq!(num(&lua, "n"), 3.0);
    assert_eq!(num(&lua, "x"), 1.0);
    assert_eq!(num(&lua, "n2"), 4.0);
}

#[test]
fn closures_and_recursion() {
    let lua = run(
        r#"
        local function counter()
            local n = 0
            return function() n = n + 1 return n end
        end
        local c = counter()
        c() c()
        third = c()
        local function fib(n) if n < 2 then return n end return fib(n - 1) + fib(n - 2) end
        f = fib(15)
        "#,
    );
    assert_eq!(num(&lua, "third"), 3.0);
    assert_eq!(num(&lua, "f"), 610.0);
}

#[test]
fn strings_and_methods() {
    let lua = run(
        r#"
        s = ("kosix"):upper() .. "-" .. string.format("%02d|%s|%x", 7, "x", 255)
        sub = string.sub("loom compositor", 1, 4)
        color = rgb(139, 92, 246)
        long = [[multi
line]]
        "#,
    );
    assert_eq!(lua.global("s").as_str(), Some("KOSIX-07|x|ff"));
    assert_eq!(lua.global("sub").as_str(), Some("loom"));
    assert_eq!(lua.global("color").as_str(), Some("#8b5cf6"));
    assert_eq!(lua.global("long").as_str(), Some("multi\nline"));
}

#[test]
fn methods_and_varargs() {
    let lua = run(
        r##"
        local obj = { v = 2 }
        function obj:scale(k) return self.v * k end
        r = obj:scale(21)
        local function count(...) return select("#", ...) end
        c = count(1, nil, 3)
        local t = {}
        table.insert(t, "a") table.insert(t, "b") table.insert(t, 1, "z")
        joined = table.concat(t, ",")
        "##,
    );
    assert_eq!(num(&lua, "r"), 42.0);
    assert_eq!(num(&lua, "c"), 3.0);
    assert_eq!(lua.global("joined").as_str(), Some("z,a,b"));
}

#[test]
fn control_flow() {
    let lua = run(
        r#"
        local i = 0
        while true do i = i + 1 if i == 5 then break end end
        w = i
        local j = 0
        repeat j = j + 2 until j >= 6
        r = j
        if w > 10 then g = "big" elseif w > 3 then g = "mid" else g = "small" end
        "#,
    );
    assert_eq!(num(&lua, "w"), 5.0);
    assert_eq!(num(&lua, "r"), 6.0);
    assert_eq!(lua.global("g").as_str(), Some("mid"));
}

#[test]
fn errors_report_lines() {
    let mut lua = Lua::new();
    let e = lua.exec("x = 1\ny = nil + 1").unwrap_err();
    assert!(e.starts_with("line 2"), "{e}");
    let e = lua.exec("x = = 2").unwrap_err();
    assert!(e.contains("line 1"), "{e}");
}

#[test]
fn eval_expression() {
    let mut lua = Lua::new();
    let v = lua.eval("2 + 2 * 10").unwrap();
    assert!(matches!(v.first(), Some(Value::Num(n)) if *n == 22.0));
    lua.eval("print('hi', 1 + 1)").unwrap();
    assert_eq!(lua.output, vec!["hi\t2".to_string()]);
}
