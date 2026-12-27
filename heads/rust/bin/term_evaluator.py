"""Run Hydra term definitions (e.g. hydra.rust.*) in Python, against the 0.18.2 kernel.

Each term compiles to a closure env -> value; functions are unary (curried). Names not defined by
the loaded modules resolve to the kernel's own Python functions. Values of hydra.core.* types are
the kernel's classes; values of other types (hydra.rust.syntax) are generic Rec / Inj / Wr.
"""

import importlib, inspect, functools, dataclasses, enum, re
from hydra.core import formatting
from hydra.core.util import CaseConvention as CC
from hydra.core.packaging import DefinitionTerm
from hydra.core.overlay.python.dsl.python import FrozenDict, Given, Left, Right, None_

NONE = None_()


def snake(s):
    return formatting.convert_case(CC.CAMEL, CC.LOWER_SNAKE, s)


def cap(s):
    return s[:1].upper() + s[1:]


def low(s):
    return s[:1].lower() + s[1:]


@dataclasses.dataclass(frozen=True)
class Rec:
    type: str
    fields: tuple


@dataclasses.dataclass(frozen=True)
class Inj:
    type: str
    field: str
    value: object


@dataclasses.dataclass(frozen=True)
class Wr:
    type: str
    value: object


def kernel_class(type_name, suffix=""):
    mod, local = type_name.rsplit(".", 1)
    return getattr(importlib.import_module(mod), local + suffix)


def is_kernel(type_name):
    return type_name.startswith("hydra.core.")


def curry(f, n):
    if n <= 1:
        return f
    return lambda a: curry(functools.partial(f, a), n - 1)


def callback_arities(f):
    """For each parameter of a kernel function, how many arguments it passes at once to a callback given there."""
    out = []
    for p in inspect.signature(f).parameters.values():
        m = re.match(
            r"(?:typing\.|collections\.abc\.)?Callable\[\[(.*)", str(p.annotation)
        )
        n, depth = 0, 0
        if m and not m.group(1).startswith("]"):
            n = 1
            for ch in m.group(1):
                if ch == "[":
                    depth += 1
                elif ch == "]":
                    if depth == 0:
                        break
                    depth -= 1
                elif ch == "," and depth == 0:
                    n += 1
        out.append(n)
    return out


def uncurry(f, n):
    def call(*args):
        r = f
        for a in args:
            r = r(a)
        return r

    return call if n > 1 else f


def adapt_callbacks(f):
    """Evaluated functions are curried; the kernel calls a callback with all its arguments at once."""
    ns = callback_arities(f)
    if all(n <= 1 for n in ns):
        return f
    return lambda *args: f(*(uncurry(a, n) if n > 1 else a for a, n in zip(args, ns)))


def external(name):
    mod, local = name.rsplit(".", 1)
    mod = mod.replace("hydra.core.lib.", "hydra.core.overlay.python.lib.")
    m = importlib.import_module(mod)
    for cand in (snake(local), snake(local) + "_"):
        if hasattr(m, cand):
            obj = getattr(m, cand)
            if not inspect.isfunction(obj):
                return obj
            n = len(inspect.signature(obj).parameters)
            return (
                curry(adapt_callbacks(obj), n) if n else obj()
            )  # sets.empty and friends are constants
    raise NameError(f"kernel has no {name} (looked for {mod}.{snake(local)})")


class Thunk:
    """A let binding: Hydra's lets are lazy, so a binding is evaluated when first used."""

    __slots__ = ("code", "env", "value")

    def __init__(self, code, env):
        self.code, self.env = code, env

    def force(self):
        if self.code is not None:
            self.value = self.code(self.env)
            self.code = self.env = None
        return self.value


class Program:
    def __init__(self, modules):
        self.terms = {}
        for m in modules:
            for d in m.definitions:
                if isinstance(d, DefinitionTerm):
                    self.terms[d.value.name.value] = d.value.body
        self.cache = {}

    def get(self, name):
        if name not in self.cache:
            if name in self.terms:
                self.cache[name] = self.compile(self.terms[name])({})
            else:
                self.cache[name] = external(name)
        return self.cache[name]

    def compile(self, t):
        kind = type(t).__name__
        method = getattr(self, "c_" + kind[4:], None)
        if method is None:
            raise NotImplementedError(f"term form {kind}")
        return method(None if kind == "TermUnit" else t.value)

    def c_Annotated(self, a):
        return self.compile(a.body)

    def c_TypeApplication(self, a):
        return self.compile(a.body)

    def c_TypeLambda(self, a):
        return self.compile(a.body)

    def c_Unit(self, _):
        return lambda env: ()

    def c_Variable(self, n):
        n = n.value

        def run(env):
            if n in env:
                v = env[n]
                return v.force() if type(v) is Thunk else v
            return self.get(n)

        return run

    def c_Lambda(self, l):
        p, body = l.parameter.value, self.compile(l.body)
        return lambda env: (lambda x: body({**env, p: x}))

    def spine(self, t):
        args = []
        while True:
            k = type(t).__name__
            if k in ("TermAnnotated", "TermTypeApplication", "TermTypeLambda"):
                t = t.value.body
            elif k == "TermApplication":
                args.append(t.value.argument)
                t = t.value.function
            else:
                return t, args[::-1]

    def c_Application(self, a):
        head, args = self.spine(a.function)
        args = args + [a.argument]
        cargs = [self.compile(x) for x in args]
        name = head.value.value if type(head).__name__ == "TermVariable" else None
        # the two lazy primitives the coder uses
        if name == "hydra.core.lib.logic.ifElse" and len(cargs) >= 3:
            c, x, y = cargs[:3]
            f, rest = (lambda env: x(env) if c(env) else y(env)), cargs[3:]
        elif name == "hydra.core.lib.optionals.match" and len(cargs) >= 3:
            m, n, j = cargs[:3]

            def f(env):
                v = m(env)
                return j(env)(v.value) if isinstance(v, Given) else n(env)

            rest = cargs[3:]
        else:
            f, rest = self.compile(head), cargs

        def run(env):
            v = f(env)
            for r in rest:
                v = v(r(env))
            return v

        return run

    def c_Let(self, let):
        cbs = [(b.name.value, self.compile(b.term)) for b in let.bindings]
        body = self.compile(let.body)

        def run(env):
            env = dict(env)
            for n, c in cbs:
                env[n] = Thunk(c, env)
            return body(env)

        return run

    def c_Literal(self, lit):
        v = lit.value
        while hasattr(v, "value"):
            v = v.value  # integer / float variants wrap once more
        return lambda env: v

    def c_List(self, xs):
        cs = [self.compile(x) for x in xs]
        return lambda env: tuple(c(env) for c in cs)

    def c_Set(self, xs):
        cs = [self.compile(x) for x in xs]
        return lambda env: frozenset(c(env) for c in cs)

    def c_Map(self, m):
        cs = [(self.compile(k), self.compile(v)) for k, v in m.items()]
        return lambda env: FrozenDict({k(env): v(env) for k, v in cs})

    def c_Pair(self, p):
        a, b = self.compile(p[0]), self.compile(p[1])
        return lambda env: (a(env), b(env))

    def c_Optional(self, o):
        if not isinstance(o, Given):
            return lambda env: NONE
        c = self.compile(o.value)
        return lambda env: Given(c(env))

    def c_Either(self, e):
        con = Left if isinstance(e, Left) else Right
        c = self.compile(e.value)
        return lambda env: con(c(env))

    def c_Record(self, r):
        tn = r.type_name.value
        fs = [(f.name.value, self.compile(f.term)) for f in r.fields]
        if not is_kernel(tn):
            return lambda env: Rec(tn, tuple((n, c(env)) for n, c in fs))
        cls = kernel_class(tn)
        names = {f.name for f in dataclasses.fields(cls)}
        ks = [(snake(n) if snake(n) in names else snake(n) + "_", c) for n, c in fs]
        return lambda env: cls(**{k: c(env) for k, c in ks})

    def c_Inject(self, i):
        tn, fname, payload = i.type_name.value, i.field.name.value, i.field.term
        c = self.compile(payload)
        if not is_kernel(tn):
            return lambda env: Inj(tn, fname, c(env))
        unit = type(payload).__name__ == "TermUnit"
        try:
            base = kernel_class(tn)
        except AttributeError:
            base = None
        if isinstance(base, type) and issubclass(base, enum.Enum):
            member = next(m for m in base if m.value.value == fname)
            return lambda env: member
        cls = kernel_class(tn, cap(fname))
        return (lambda env: cls()) if unit else (lambda env: cls(c(env)))

    def c_Wrap(self, w):
        tn, c = w.type_name.value, self.compile(w.body)
        if not is_kernel(tn):
            return lambda env: Wr(tn, c(env))
        cls = kernel_class(tn)
        return lambda env: cls(c(env))

    def c_Unwrap(self, _):
        return lambda env: (lambda x: x.value)

    def c_Project(self, p):
        tn, fname = p.type_name.value, p.field_name.value
        if not is_kernel(tn):
            return lambda env: (lambda r: dict(r.fields)[fname])

        def get(r):
            return (
                getattr(r, snake(fname))
                if hasattr(r, snake(fname))
                else getattr(r, snake(fname) + "_")
            )

        return lambda env: get

    def c_Cases(self, cs):
        tn = cs.type_name.value
        alts = {a.name.value: self.compile(a.handler) for a in cs.cases}
        default = cs.default.value if isinstance(cs.default, Given) else None
        cdefault = None if default is None else self.compile(default)
        local = tn.rsplit(".", 1)[1]
        kern = is_kernel(tn)

        def run(env):
            def match(v):
                if not kern:
                    field, payload = v.field, v.value
                elif isinstance(v, enum.Enum):
                    field, payload = v.value.value, ()
                else:
                    field, payload = (
                        low(type(v).__name__[len(local) :]),
                        getattr(v, "value", ()),
                    )
                if field in alts:
                    return alts[field](env)(payload)
                if cdefault is None:
                    raise ValueError(f"no case for {field} of {tn}")
                return cdefault(env)

            return match

        return run
