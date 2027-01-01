---
title: "Damn for Java developers"
description: "Coming to Damn from Java: what feels familiar, what's different, side-by-side code, the mistakes you'll make, and how to move Java code over by hand, since there's no automatic porter for Java."
---

# Coming from Java

You'll find a lot here you already trust: static types, interfaces, enums,
generics, a compiler that makes you handle errors, and "write once, run
anywhere". The difference is where it runs. Damn doesn't need a JVM: it
compiles to native code, JavaScript for the web, Flutter or SwiftUI for
iOS, and Jetpack Compose for Android.

And there's less to type. No `public static void main`, no getters and
setters, no build file to get a hello world going.

This page is for deciding whether it's worth it, and then getting
something real done by the end of the afternoon.

## Why you might like it

- **One codebase, every platform.** The same components build as a web
  page, a Flutter app for iOS and Android, or native SwiftUI and Jetpack
  Compose apps. The same logic runs as a native program, on Node, or as a
  server. Games run natively, in the browser on WebGPU, and on phones.
- **A compiler you can lean on.** It checks every type, that a `match`
  covers every case, that a `throws` function is handled (yes, like checked
  exceptions), and that a value that may be `nil` is checked before use.
  The `NullPointerException` you know so well has little room left: only
  values from outside (parsed JSON is `Any`) are yours to check.
- **Familiar shapes.** `class`, `interface`, `enum`, `<T>` generics,
  `private`, `try`/`catch`/`finally`, lambdas, and list methods that read
  like streams.
- **Less ceremony.** Classes don't need a constructor: `Account(1, 500)`
  gives the fields in order. Functions live at the top of a file, with no
  class around them. `damn new server my-api` gives a project that runs.

What it doesn't do yet (the full list is [Known limitations](../limitations.md)):

- It's one maintainer, before 1.0. A minor release may still change the
  language; the changelog says what to write instead.
- **No class inheritance.** A class meets interfaces (`class B: Shape`); it
  can't extend another class. No abstract classes either.
- **No overloading.** Each function has one name and one list of parameters;
  the last ones may have defaults (`func f(a: Int, b: Int = 2)`).
- **No Maven Central.** `damn add` brings in npm and PyPI packages (it ports
  them); Java libraries don't come along, and there's no JVM interop.
- Servers run on one thread: `async` handlers take turns while they wait,
  but busy work holds the others up (use `spawn` for it). No HTTP/2. No
  step-by-step debugger yet.
- An `Int` is exact up to 2^63 natively, as a `long`, but only 2^53 on the
  web and Node. Past that the program stops rather than wrap. `big` has
  `BigInteger` and `BigDecimal`'s jobs.

## Your idiom, in Damn

| Java | Damn |
| --- | --- |
| `final int x = 1;` | `let x = 1` (the type is worked out) |
| `int x = 1;` | `var x = 1` |
| `public static int add(int a, int b) { return a + b; }` | `func add(a: Int, b: Int) -> Int { a + b }` (top level, the last expression is the result) |
| `int`, `long`, `double`, `boolean`, `String` | `Int`, `Int`, `Float`, `Bool`, `String` |
| `x -> x * 2` | `(x) -> x * 2` |
| `null` | `nil`, and only where the type says `T?` |
| `Optional<String>` | `String?` |
| `opt.orElse("y")` | `opt ?? "y"` |
| `cond ? a : b` | `if cond { a } else { b }` |
| `a.equals(b)` | `a == b` (values; both sides one type) |
| `x += 1`, `x++` | `x = x + 1` |
| `throws IOException`, `try { } catch (IOException e) { }` | `func f() throws -> T`, `try { } catch e { } finally { }` |
| An error the caller should look at | `-> Result<Int, String>`, giving `ok(v)` or `err(e)`; `?` passes the error up |
| `class Point { final int x; ... constructor ... }` | `class Point { let x: Int }`, made with `Point(1)`; or an `init` |
| `private String vin;` | `private let vin: String` (everything else is public) |
| `interface Shape { double area(); }` | `interface Shape { func area() -> Float }` |
| `class Square implements Shape` | `class Square: Shape { ... }` |
| `class Square extends Rect` | Not there: meet an interface, and hold a `Rect` in a field |
| `enum Color { RED, GREEN }` | `enum Color { Red, Green }` |
| `sealed interface` + `record`s, `switch` patterns | `enum Payment { Card(last4: String), Cash }` and `match` with `case` |
| `static <T> T first(List<T> xs)` | `func first<T>(xs: [T]) -> T?` |
| `List<String>`, `new ArrayList<>()` | `[String]`, `[]` |
| `Map<String, Integer>` | `dict.create()` (or a record, `{"a": 1}`, when the keys are fixed) |
| `list.stream().filter(...).map(...).collect(toList())` | `list.filter(...).map(...)` |
| `String.format("%s has %d", n, c)`, `StringBuilder` | `n + " has " + c` |
| `System.out.println(x)` | `print(x)` |
| `CompletableFuture`, `.get()` | `async func`, `await` |
| `Thread.sleep(100)` (in an async function) | `wait 100` |
| `executor.submit(() -> work())` | `spawn work()`, then `task.done()`, `task.result()` |
| `package com.acme.util; import com.acme.util.Strings;` | `import "./strings.dn" as strings` |
| JUnit's `@Test void adds() { assertEquals(...) }` | `spec "..." { it "adds" { expect a == b } }`, run with `damn test` |
| Maven / Gradle dependencies | `damn add <npm package>` or `damn add pypi:<package>` |
| Spring's `@GetMapping("/books/{id}")` | `server.listen(8080, handle)` and `server.route("/books/:id", path)` |

## Side by side

### Interfaces and classes

```java
interface Shape {
    double area();
    String name();
}

record Circle(double r) implements Shape {
    public double area() { return 3.14159 * r * r; }
    public String name() { return "circle"; }
}

record Rect(double w, double h) implements Shape {
    public double area() { return w * h; }
    public String name() { return "rectangle"; }
}

public class Main {
    public static void main(String[] args) {
        List<Shape> shapes = List.of(new Circle(1.0), new Rect(2.0, 3.0));
        for (Shape s : shapes) {
            System.out.println(s.name() + ": " + s.area());
        }
    }
}
```

```elysium
interface Shape {
    func area() -> Float
    func name() -> String
}

class Circle: Shape {
    let r: Float
    func area() -> Float { 3.14159 * r * r }
    func name() -> String { "circle" }
}

class Rect: Shape {
    let w: Float
    let h: Float
    func area() -> Float { w * h }
    func name() -> String { "rectangle" }
}

func main() {
    let shapes: [Shape] = [Circle(1.0), Rect(2.0, 3.0)]
    for s in shapes {
        print(s.name() + ": " + s.area())
    }
}
```

```text
circle: 3.14159
rectangle: 6.0
```

No `new`, no `public`, no class to hold `main`. Fields are used by name
inside methods, without `this.`.

### Streams

```java
record Employee(String name, String dept, int salary) {}

var staff = List.of(
    new Employee("Ann", "eng", 120),
    new Employee("Bo", "ops", 90),
    new Employee("Cy", "eng", 105));

var engineers = staff.stream()
    .filter(e -> e.dept().equals("eng"))
    .sorted(Comparator.comparingInt(Employee::salary).reversed())
    .map(Employee::name)
    .toList();
System.out.println(engineers);
int payroll = staff.stream().mapToInt(Employee::salary).sum();
System.out.println("payroll: " + payroll);
System.out.println(staff.stream().anyMatch(e -> e.dept().equals("ops")));
```

```elysium
class Employee {
    let name: String
    let dept: String
    let salary: Int
}

func main() {
    let staff = [
        Employee("Ann", "eng", 120),
        Employee("Bo", "ops", 90),
        Employee("Cy", "eng", 105)
    ]
    let engineers = staff
        .filter((e) -> e.dept == "eng")
        .sorted((a, b) -> b.salary - a.salary)
        .map((e) -> e.name)
    print(engineers)
    let payroll = staff.map((e) -> e.salary).reduce((a, b) -> a + b, 0)
    print("payroll: " + payroll)
    let anyOps = staff.any((e) -> e.dept == "ops")
    print(anyOps)
}
```

```text
["Ann", "Cy"]
payroll: 315
true
```

No `stream()` and no `collect`: lists have the methods themselves, and
each gives a list back.

### A sealed hierarchy and a switch

```java
sealed interface Payment permits Card, Transfer, Cash {}
record Card(String last4) implements Payment {}
record Transfer(String iban) implements Payment {}
record Cash() implements Payment {}

static String describe(Payment p) {
    return switch (p) {
        case Card c -> "card ending " + c.last4();
        case Transfer t -> "transfer from " + t.iban().substring(0, 4) + "…";
        case Cash c -> "cash";
    };
}
```

```elysium
enum Payment {
    Card(last4: String)
    Transfer(iban: String)
    Cash
}

/// Summary: How a payment shows on a receipt.
func describe(p: Payment) -> String {
    match p {
        case Card(last4) => "card ending " + last4
        case Transfer(iban) => "transfer from " + iban.substring(0, 4) + "…"
        case Cash => "cash"
    }
}

func main() {
    for p in [Card("4242"), Transfer("DE89370400440532013000"), Cash] {
        print(describe(p))
    }
}
```

```text
card ending 4242
transfer from DE89…
cash
```

An enum's cases carry data, so this is one declaration instead of four.
Leave a case out of the `match` and it doesn't compile, just as with a
sealed `switch`.

### Optional, exceptions and Result

```java
Optional<Account> findAccount(int id) {
    return accounts.stream().filter(a -> a.id == id).findFirst();
}

int withdraw(int id, int amount) throws BankException {
    Account acct = findAccount(id)
        .orElseThrow(() -> new BankException("no account " + id));
    if (acct.balance < amount) throw new BankException("not enough money in " + id);
    acct.balance -= amount;
    return acct.balance;
}

int payInTwo(int id, int amount) throws BankException {
    withdraw(id, amount / 2);
    return withdraw(id, amount - amount / 2);
}
```

```elysium
class Account {
    let id: Int
    var balance: Int
}

let accounts = [Account(1, 500), Account(2, 40)]

/// Summary: The account with this id, or nil.
func findAccount(id: Int) -> Account? {
    accounts.find((a) -> a.id == id)
}

/// Summary: Takes money out of an account, or says why it can't.
func withdraw(id: Int, amount: Int) -> Result<Int, String> {
    let acct = findAccount(id)
    if acct == nil {
        return err("no account " + id)
    }
    if acct.balance < amount {
        return err("not enough money in " + id)
    }
    acct.balance = acct.balance - amount
    ok(acct.balance)
}

/// Summary: Pays a bill in two parts; stops at the first error.
func payInTwo(id: Int, amount: Int) -> Result<Int, String> {
    withdraw(id, amount / 2)?
    withdraw(id, amount - amount / 2)
}

func main() {
    print(payInTwo(1, 300))
    print(payInTwo(2, 300))
    print(payInTwo(9, 10))
}
```

```text
ok(200)
err("not enough money in 2")
err("no account 9")
```

`?` after a call that gives a `Result` returns its error at once, as a
`throws` does, but the error is a value the caller can see in the type.
Damn has `throws` too (`func f() throws -> Int`), checked as Java checks
its checked exceptions; use it when the caller would only pass the error
on.

## Gotchas for Java developers

- **No `extends`.** Share behaviour through interfaces, functions at the top
  of a file, and fields that hold another object.
- **No overloading.** Give the parameter a default (`b: Int = 2`) where the
  overloads only leave something out, else give the functions different names.
- **No `new`.** `Point(1, 2)` (or `Point.new(1, 2)`).
- **No semicolons.** A statement ends at the line.
- **No ternary.** `if` is an expression: `let label = if n > 5 { "big" } else { "small" }`.
- **No `+=` or `++`.** `count = count + 1`.
- **`match`, not `switch`.** Each arm starts with `case` and has `=>`; there's
  no fall-through and no `break`.
- **`==` compares values.** There's no `.equals()` dance for strings, and
  comparing a number with a string is a compile error.
- **Records are not Java records.** `{"name": "Ann"}` (quoted keys) is a
  value made on the spot, like a small JSON object. For a named type, write
  a `class`.
- **`let` is `final`.** A `let` field is set once, when the object is made
  (or in `init`); a `var` field can change.
- **Strings join with `+`**, and numbers join in by themselves. No
  `String.format` needed.
- **Modules are lowercase:** `math.sqrt`, `json.parse`, `string.toBytes`,
  not `Math.sqrt`.
- **No bit operators.** `bits.and(a, b)`, `bits.or`, `bits.shiftLeft(a, n)`.
- **One "nothing", and it's checked.** You can't call a method on an
  `Account?` until you've checked it (`if acct != nil`) or given a default.
- **Public functions want a `/// Summary:` comment**: a one-line Javadoc,
  checked by the compiler.

## Bringing your code over

There's no automatic porter for Java. `damn port-js` and `damn port-py`
exist because JavaScript and Python packages are the ones `damn add` pulls
from npm and PyPI; nothing reads `.java` files yet. Moving Java code is a
rewrite, and it usually goes like this:

1. **Start with the model.** Each class with fields becomes a `class` with
   `let` (final) and `var` fields. Drop the constructor if it only sets
   fields; keep an `init` if it does more. Getters and setters go away:
   read `p.x`, set `p.x = 2` on a `var`.
2. **Flatten the hierarchy.** An abstract base class becomes an
   `interface`, its shared code top-level functions that take the
   interface. A sealed hierarchy of records becomes one `enum` with data.
3. **Static methods and utility classes** become functions at the top of a
   file. A package becomes a folder of files, each imported with
   `import "./file.dn" as name`.
4. **`Optional<T>` and nullable fields** become `T?`. **Checked
   exceptions** become `throws`, or a `Result` where the caller should look
   at the error. There are no unchecked exceptions: a function that
   throws says `throws`, and so does each caller up to the one that
   catches.
5. **Streams** become list methods. **`Map<String, V>`** becomes a `dict`,
   or a record when the keys are fixed.
6. **Threads and executors** become `async func` for waiting (HTTP, timers)
   and `spawn` for busy work.
7. **Libraries** come from npm or PyPI instead: find the package that does
   the job and `damn add` it. The standard modules cover a lot that needs a
   library in Java: `http`, `json`, `sql` (SQLite and PostgreSQL, with a
   query builder), `server`, `regex`, `datetime`, `crypto`, `hash`.
8. **JUnit tests** become `spec` blocks next to the code. Port them first:
   they tell you when the rewrite is done.

Run `damn check` after every file. Its errors name the problem and usually
the fix.

## Next steps

- `npm install -g damn-lang`, then `damn new server my-api` (or `app`,
  `web`, `game`, `cli`, `service`). [What do you want to make?](../build.md)
- Try it without installing anything: the [playground](../play/).
- Start from something that works: the [templates](../templates/).
- The short guides, one topic each: [guide](../guide/).
- The whole language on one page: [the compact guide](../ai.md), then
  [SYNTAX](../SYNTAX.md) when you want every detail.
