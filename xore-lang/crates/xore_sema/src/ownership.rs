//! Analiza własności: przeniesienia wartości z listami `[T]` i ich bezpieczeństwo.
//!
//! Działa na gotowym HIR jednej funkcji, po sprawdzeniu typów. Wartość typu z listą
//! (`Type::is_owned`) ma jednego właściciela:
//!
//! - użycie zmiennej tam, gdzie wartość "odchodzi" (`let b = a`, `return a`, argument `own`,
//!   pole nowej struktury, `lista.push(a)`...) ją **przenosi**: HIR dostaje `Move` zamiast `Local`,
//!   a dalsze użycie `a` to błąd E0413 (dopóki `a` nie dostanie nowej wartości),
//! - wszędzie indziej wartość jest tylko **pożyczana** (zwykły argument, `a.len()`, `a[i]`,
//!   `for x in a`, `match a`) i zostaje u właściciela,
//! - nie można przenieść wartości, która nie należy do zmiennej: pola, elementu listy,
//!   pożyczonego parametru (E0414) — trzeba ją skopiować `.clone()`,
//! - nie można zmienić listy, po której właśnie idzie pętla `for` albo z której `match`
//!   pożyczył wartości (E0415).
//!
//! Przepływ sterowania: stan (zbiór przeniesionych zmiennych) rozdziela się na gałęzie `if`
//! i `match` i łączy po nich (zmienna przeniesiona w jednej gałęzi jest potem "może przeniesiona",
//! więc też nie wolno jej użyć). Ciało pętli sprawdzamy dwa razy: drugi raz ze stanem po
//! pierwszym obrocie — tak wychodzi przeniesienie w poprzednim obrocie pętli.

use std::collections::HashMap;

use xore_diagnostics::{Diagnostic, E0413, E0414, E0415};
use xore_span::Span;

use crate::analyzer::Analyzer;
use crate::hir::{
    Block, Body, Expr, ExprKind, Local, LocalId, MatchArm, Ownership, ParamMode, Pattern, Place,
    PlaceKind, Stmt,
};
use crate::types::Type;

/// Sprawdza funkcję i oznacza przeniesienia (`Local` → `Move`) w jej HIR.
pub fn check_body(analyzer: &mut Analyzer<'_>, body: &mut Body) {
    let mut checker = OwnershipChecker {
        analyzer,
        locals: &body.locals,
        state: Some(HashMap::new()),
        loops: Vec::new(),
        frozen: Vec::new(),
        quiet: 0,
    };
    checker.block(&mut body.block, Use::Move);
    if let Some(ensures) = &mut body.ensures {
        checker.expr(&mut ensures.condition, Use::Borrow);
    }
}

/// Jak wyrażenie używa swojej wartości.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// wartość odchodzi (do nowej zmiennej, struktury, wyniku funkcji...)
    Move,
    /// wartość jest tylko czytana, właściciel ją zachowuje
    Borrow,
}

/// Przeniesione zmienne i miejsce przeniesienia. `None` — ten punkt programu jest nieosiągalny
/// (np. zaraz po `return`).
type State = Option<HashMap<LocalId, Span>>;

struct LoopState {
    /// Stany przy `break` (łączą się ze stanem po pętli).
    breaks: Vec<State>,
    /// Stany przy `continue` (łączą się ze stanem na końcu obrotu).
    continues: Vec<State>,
}

struct OwnershipChecker<'c, 'a> {
    analyzer: &'c mut Analyzer<'a>,
    locals: &'c [Local],
    state: State,
    loops: Vec<LoopState>,
    /// Zmienne, których nie wolno teraz zmieniać, i miejsce, gdzie zostały pożyczone.
    frozen: Vec<(LocalId, Span)>,
    /// Większe od zera w pierwszym przejściu przez pętlę (wtedy nie zgłaszamy błędów;
    /// drugie przejście znajdzie te same i dodatkowo te z poprzedniego obrotu).
    quiet: u32,
}

impl OwnershipChecker<'_, '_> {
    fn is_owned(&self, ty: &Type) -> bool {
        self.analyzer.is_owned(ty)
    }

    fn report(&mut self, error: Diagnostic) {
        if self.quiet == 0 {
            self.analyzer.report(error);
        }
    }

    // ---------- bloki i instrukcje ----------

    fn block(&mut self, block: &mut Block, usage: Use) {
        for statement in &mut block.statements {
            match statement {
                Stmt::Let { local, value } => {
                    self.expr(value, Use::Move);
                    self.revive(*local);
                }
                Stmt::LetElse {
                    local,
                    value,
                    otherwise,
                } => {
                    self.expr(value, Use::Move);
                    let before = self.state.clone();
                    self.block(otherwise, Use::Move);
                    self.state = before; // `otherwise` zawsze wychodzi z funkcji
                    self.revive(*local);
                }
                Stmt::Expr(expr) => self.expr(expr, Use::Borrow),
            }
        }
        // Wartość bloku z listami zawsze z niego wychodzi (zmienne bloku zaraz znikną),
        // więc ją przenosimy; jeśli otoczenie tylko ją czyta, stanie się zmienną tymczasową.
        if let Some(tail) = &mut block.tail {
            let tail_usage = if self.is_owned(&tail.ty) {
                Use::Move
            } else {
                usage
            };
            self.expr(tail, tail_usage);
        }
    }

    // ---------- wyrażenia ----------

    fn expr(&mut self, expr: &mut Expr, usage: Use) {
        let span = expr.span;
        let owned = self.is_owned(&expr.ty);

        // Nowa wartość z listami, która jest tylko czytana: nikt jej nie przejmie, więc
        // zostaje zmienną tymczasową, zwalnianą na końcu instrukcji.
        if usage == Use::Borrow && owned && !borrows_existing_value(expr) {
            self.expr(expr, Use::Move);
            let inner = std::mem::replace(&mut expr.kind, ExprKind::Unit);
            let ty = expr.ty.clone();
            expr.kind = ExprKind::Temporary(Box::new(Expr {
                kind: inner,
                ty,
                span,
            }));
            return;
        }

        match &mut expr.kind {
            ExprKind::Local(local) | ExprKind::Move(local) => {
                let local = *local;
                if !owned {
                    return;
                }
                self.require_not_moved(local, span);
                if usage == Use::Move && self.move_local(local, span) {
                    expr.kind = ExprKind::Move(local);
                }
            }
            ExprKind::Field { object, .. } => {
                if usage == Use::Move && owned && !self.is_temporary_root(object) {
                    self.report_partial_move(span, "a field");
                }
                self.expr(object, Use::Borrow);
            }
            ExprKind::Index { array, index } => {
                if usage == Use::Move && owned {
                    self.report_partial_move(span, "an element");
                }
                self.expr(array, Use::Borrow);
                self.expr(index, Use::Borrow);
            }

            ExprKind::Call {
                function,
                arguments,
            } => {
                let modes = self.analyzer.functions[*function].modes.clone();
                for (position, argument) in arguments.iter_mut().enumerate() {
                    match modes.get(position) {
                        Some(ParamMode::Own) => self.expr(argument, Use::Move),
                        Some(ParamMode::Mut) => {
                            self.expr(argument, Use::Borrow);
                            self.mutation(argument, true);
                        }
                        _ => self.expr(argument, Use::Borrow),
                    }
                }
            }
            ExprKind::Format(pieces) => {
                for piece in pieces {
                    self.expr(piece, Use::Borrow);
                }
            }
            ExprKind::Struct { fields, .. }
            | ExprKind::Variant { fields, .. }
            | ExprKind::Array(fields)
            | ExprKind::List(fields) => {
                for field in fields {
                    self.expr(field, Use::Move);
                }
            }
            ExprKind::ArrayRepeat { value, .. } => {
                if self.is_owned(&value.ty) {
                    let error = Diagnostic::error(&E0414, value.span)
                        .label("this value owns a list, so it cannot be repeated")
                        .help("build the array element by element, e.g. with `.clone()`");
                    self.report(error);
                }
                self.expr(value, Use::Borrow);
            }
            ExprKind::Some(value) => self.expr(value, Use::Move),
            ExprKind::ListPush { list, value } => {
                self.expr(value, Use::Move);
                self.expr(list, Use::Borrow);
                self.mutation(list, true);
            }
            ExprKind::ListPop(list) => {
                self.expr(list, Use::Borrow);
                self.mutation(list, true);
            }
            ExprKind::Temporary(inner) => self.expr(inner, Use::Move),
            ExprKind::ListLen(inner)
            | ExprKind::Clone(inner)
            | ExprKind::StrLen(inner)
            | ExprKind::Cast(inner) => self.expr(inner, Use::Borrow),
            ExprKind::Unary { operand, .. } => self.expr(operand, Use::Borrow),
            ExprKind::Binary { left, right, .. } => {
                self.expr(left, Use::Borrow);
                self.expr(right, Use::Borrow);
            }
            ExprKind::StrByte { text, index } => {
                self.expr(text, Use::Borrow);
                self.expr(index, Use::Borrow);
            }
            ExprKind::StrSlice {
                text, start, end, ..
            } => {
                self.expr(text, Use::Borrow);
                self.expr(start, Use::Borrow);
                self.expr(end, Use::Borrow);
            }
            ExprKind::Assert { condition, .. } => self.expr(condition, Use::Borrow),

            ExprKind::Block(block) => self.block(block, usage),
            ExprKind::If {
                condition,
                then_block,
                else_block,
            } => {
                self.expr(condition, Use::Borrow);
                let before = self.state.clone();
                self.block(then_block, usage);
                let after_then = std::mem::replace(&mut self.state, before);
                if let Some(else_block) = else_block {
                    self.block(else_block, usage);
                }
                self.merge(after_then);
            }
            ExprKind::Match { scrutinees, arms } => self.match_expr(scrutinees, arms, usage),
            ExprKind::While { condition, body } => {
                self.repeat(|checker| {
                    checker.expr(condition, Use::Borrow);
                    let after_condition = checker.state.clone();
                    checker.block(body, Use::Borrow);
                    after_condition
                });
            }
            ExprKind::ForRange {
                start, end, body, ..
            } => {
                self.expr(start, Use::Borrow);
                self.expr(end, Use::Borrow);
                self.repeat(|checker| {
                    let before = checker.state.clone();
                    checker.block(body, Use::Borrow);
                    before
                });
            }
            ExprKind::ForArray { array, body, .. } => {
                self.expr(array, Use::Borrow);
                let frozen = place_root(array).map(|root| (root, array.span));
                self.frozen.extend(frozen);
                self.repeat(|checker| {
                    let before = checker.state.clone();
                    checker.block(body, Use::Borrow);
                    before
                });
                if frozen.is_some() {
                    self.frozen.pop();
                }
            }
            ExprKind::Break => {
                let state = self.state.take();
                if let Some(current) = self.loops.last_mut() {
                    current.breaks.push(state);
                }
            }
            ExprKind::Continue => {
                let state = self.state.take();
                if let Some(current) = self.loops.last_mut() {
                    current.continues.push(state);
                }
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value, Use::Move);
                }
                self.state = None;
            }
            ExprKind::Fail(value) => {
                self.expr(value, Use::Move);
                self.state = None;
            }
            ExprKind::Try(value) => self.expr(value, Use::Move),
            ExprKind::Catch { value, fallback } | ExprKind::OrElse { value, fallback } => {
                self.expr(value, Use::Move);
                let before = self.state.clone();
                self.expr(fallback, Use::Move);
                self.merge(before);
            }
            ExprKind::Assign { target, op, value } => {
                self.expr(value, Use::Move);
                self.assign(target, op.is_some(), span);
            }

            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Unit
            | ExprKind::None => {}
        }
    }

    fn match_expr(&mut self, scrutinees: &mut [Expr], arms: &mut [MatchArm], usage: Use) {
        for scrutinee in scrutinees.iter_mut() {
            self.expr(scrutinee, Use::Borrow);
        }
        // Nazwy z wzorców pożyczają części dopasowanej wartości: póki ich używamy,
        // wartości nie wolno zmieniać.
        let mut frozen = Vec::new();
        for scrutinee in scrutinees.iter() {
            let borrows_parts = arms
                .iter()
                .any(|arm| arm.patterns.iter().any(|pattern| self.binds_owned(pattern)));
            if let (true, Some(root)) = (borrows_parts, place_root(scrutinee)) {
                frozen.push((root, scrutinee.span));
            }
        }
        let frozen_count = frozen.len();
        self.frozen.extend(frozen);

        let before = self.state.clone();
        let mut merged: State = None;
        for arm in arms.iter_mut() {
            self.state = before.clone();
            if let Some(guard) = &mut arm.guard {
                self.expr(guard, Use::Borrow);
            }
            self.expr(&mut arm.body, usage);
            let after = self.state.take();
            merged = merge_states(merged, after);
        }
        self.state = merged;
        self.frozen.truncate(self.frozen.len() - frozen_count);
    }

    /// Czy wzorzec wiąże nazwę z wartością, która ma właściciela (czyli ją pożycza)?
    fn binds_owned(&self, pattern: &Pattern) -> bool {
        match pattern {
            Pattern::Binding(local) => self.is_owned(&self.locals[*local].ty),
            Pattern::Variant { fields, .. } => fields.iter().any(|field| self.binds_owned(field)),
            Pattern::Some(inner) => self.binds_owned(inner),
            Pattern::Or(alternatives) => alternatives
                .iter()
                .any(|alternative| self.binds_owned(alternative)),
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } | Pattern::None => {
                false
            }
        }
    }

    /// Pętla: ciało sprawdzamy drugi raz ze stanem po pierwszym obrocie, żeby wykryć użycie
    /// wartości przeniesionej w poprzednim obrocie. `body` zwraca stan w miejscu, w którym pętla
    /// może się zakończyć bez `break` (po sprawdzeniu warunku albo przed obrotem).
    fn repeat(&mut self, mut body: impl FnMut(&mut Self) -> State) {
        let entry = self.state.clone();

        self.quiet += 1;
        self.loops.push(LoopState {
            breaks: Vec::new(),
            continues: Vec::new(),
        });
        body(self);
        let first = self.loops.pop().expect("pętla jest na stosie");
        let mut end_of_turn = self.state.take();
        for state in first.continues {
            end_of_turn = merge_states(end_of_turn, state);
        }
        self.quiet -= 1;

        // Drugi obrót: zaczyna się albo od wejścia, albo od końca pierwszego obrotu.
        self.state = merge_states(entry, end_of_turn);
        self.loops.push(LoopState {
            breaks: Vec::new(),
            continues: Vec::new(),
        });
        let exit = body(self);
        let second = self.loops.pop().expect("pętla jest na stosie");

        let mut after = merge_states(exit, self.state.take());
        for state in second.continues.into_iter().chain(second.breaks) {
            after = merge_states(after, state);
        }
        self.state = after;
    }

    // ---------- przypisania i zmiany ----------

    fn assign(&mut self, target: &mut Place, compound: bool, span: Span) {
        if let PlaceKind::Local(local) = target.kind {
            if compound {
                self.require_not_moved(local, span);
            }
            self.check_not_frozen(local, span);
            if self.is_owned(&target.ty) && self.locals[local].ownership == Ownership::Borrowed {
                self.report_borrowed_change(local, span);
            }
            if !compound {
                self.revive(local);
            }
            return;
        }
        // Pole albo element: zmienna, do której należą, musi mieć wartość i nie może być pożyczona.
        let root = place_local(target);
        self.require_not_moved(root, span);
        self.check_not_frozen(root, span);
        if self.is_owned(&target.ty) && self.locals[root].ownership == Ownership::Borrowed {
            self.report_borrowed_change(root, span);
        }
        self.place_indices(target);
    }

    /// Indeksy w miejscu przypisania (`a[i].x = ...`) to zwykłe wyrażenia.
    fn place_indices(&mut self, place: &mut Place) {
        match &mut place.kind {
            PlaceKind::Local(_) => {}
            PlaceKind::Field { base, .. } => self.place_indices(base),
            PlaceKind::Index { base, index } => {
                self.place_indices(base);
                self.expr(index, Use::Borrow);
            }
        }
    }

    /// Miejsce `value` zostanie zmienione (argument `mut`, `push`, `pop`).
    fn mutation(&mut self, value: &Expr, changes_list: bool) {
        let Some(root) = place_root(value) else {
            return;
        };
        self.check_not_frozen(root, value.span);
        let owned = self.is_owned(&value.ty) || changes_list;
        if owned
            && self.locals[root].ownership == Ownership::Borrowed
            && self.is_owned(&self.locals[root].ty)
        {
            self.report_borrowed_change(root, value.span);
        }
    }

    fn check_not_frozen(&mut self, local: LocalId, span: Span) {
        let Some(&(_, borrowed_at)) = self
            .frozen
            .iter()
            .rev()
            .find(|(frozen, _)| *frozen == local)
        else {
            return;
        };
        let name = self.locals[local].name.clone();
        let error = Diagnostic::error(&E0415, span)
            .label(format!("`{name}` is changed here"))
            .secondary(borrowed_at, format!("while `{name}` is borrowed here"))
            .note("a loop or `match` that reads parts of a value needs it to stay unchanged");
        self.report(error);
    }

    fn report_borrowed_change(&mut self, local: LocalId, span: Span) {
        let name = self.locals[local].name.clone();
        let error = Diagnostic::error(&E0415, span)
            .label(format!(
                "`{name}` is borrowed, so its lists cannot be changed"
            ))
            .help(format!(
                "make an own copy first: `let mut copy : ... = {name}.clone();`"
            ));
        self.report(error);
    }

    // ---------- stan ----------

    /// Zmienna dostaje (nową) wartość: znowu jest jej właścicielem.
    fn revive(&mut self, local: LocalId) {
        if let Some(state) = &mut self.state {
            state.remove(&local);
        }
    }

    /// Przenosi wartość zmiennej. Zwraca `false`, gdy nie wolno (błąd jest zgłoszony).
    fn move_local(&mut self, local: LocalId, span: Span) -> bool {
        let name = self.locals[local].name.clone();
        let error = match self.locals[local].ownership {
            Ownership::Owned | Ownership::Temporary => {
                if self.frozen.iter().any(|(frozen, _)| *frozen == local) {
                    self.check_not_frozen(local, span);
                    return false;
                }
                if let Some(state) = &mut self.state {
                    state.insert(local, span);
                }
                return true;
            }
            Ownership::Borrowed => Diagnostic::error(&E0414, span)
                .label(format!("`{name}` is borrowed, so it cannot be moved"))
                .help(format!(
                    "make a copy: `{name}.clone()`, or take the parameter with `own`"
                )),
            Ownership::MutBorrowed => Diagnostic::error(&E0414, span)
                .label(format!(
                    "`{name}` belongs to the caller, so it cannot be moved"
                ))
                .help(format!("make a copy: `{name}.clone()`")),
        };
        self.report(error);
        false
    }

    fn require_not_moved(&mut self, local: LocalId, span: Span) {
        let Some(moved_at) = self
            .state
            .as_ref()
            .and_then(|state| state.get(&local))
            .copied()
        else {
            return;
        };
        let name = self.locals[local].name.clone();
        let mut error = Diagnostic::error(&E0413, span)
            .label(format!("`{name}` is used here after it was moved"));
        error = if moved_at == span {
            error.note("it was moved here in the previous turn of the loop")
        } else {
            error.secondary(moved_at, format!("`{name}` was moved here"))
        };
        error = error.help(format!(
            "give `{name}` a new value first, or move a copy: `{name}.clone()`"
        ));
        self.report(error);
        // Jeden błąd na przeniesienie wystarczy.
        if let Some(state) = &mut self.state {
            state.remove(&local);
        }
    }

    fn report_partial_move(&mut self, span: Span, what: &str) {
        let error = Diagnostic::error(&E0414, span)
            .label(format!("this moves {what} out of a value that owns it"))
            .help("make a copy with `.clone()`, or take it apart with `match`");
        self.report(error);
    }

    /// Czy wartość należy do zmiennej pomocniczej `..base` (z niej wolno przenosić pola)?
    fn is_temporary_root(&self, object: &Expr) -> bool {
        place_root(object).is_some_and(|root| self.locals[root].ownership == Ownership::Temporary)
    }

    fn merge(&mut self, other: State) {
        let current = self.state.take();
        self.state = merge_states(current, other);
    }
}

/// Czy wyrażenie czyta wartość, która już ma właściciela (zmienną, jej pole, element)?
fn borrows_existing_value(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Local(_)
            | ExprKind::Move(_)
            | ExprKind::Field { .. }
            | ExprKind::Index { .. }
            | ExprKind::Temporary(_)
    )
}

/// Po połączeniu dróg zmienna jest przeniesiona, jeśli była przeniesiona na którejkolwiek.
fn merge_states(a: State, b: State) -> State {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some(mut a), Some(b)) => {
            for (local, span) in b {
                a.entry(local).or_insert(span);
            }
            Some(a)
        }
    }
}

/// Zmienna, w której leży miejsce `x`, `x.pole`, `x[i]` (dla innych wyrażeń `None`).
pub fn place_root(expr: &Expr) -> Option<LocalId> {
    match &expr.kind {
        ExprKind::Local(local) | ExprKind::Move(local) => Some(*local),
        ExprKind::Field { object, .. } => place_root(object),
        ExprKind::Index { array, .. } => place_root(array),
        _ => None,
    }
}

fn place_local(place: &Place) -> LocalId {
    match &place.kind {
        PlaceKind::Local(local) => *local,
        PlaceKind::Field { base, .. } | PlaceKind::Index { base, .. } => place_local(base),
    }
}
