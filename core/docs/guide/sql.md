---
title: Databases
description: sql.open for SQLite and PostgreSQL, queries with parameters, the query builder, migrations
modules: sql
---

# Databases

`sql.open("app.db")` opens SQLite, on every computer target.
`sql.open("postgres://user:password@host:5432/db")` opens PostgreSQL. Both take
the same calls. `open` gives `nil` when it can't open the database, and then
`sql.lastError` says why. `query` and `all` give `nil` when the SQL fails.

- `db.query(sql, params)` gives rows as records, and `db.run(sql, params)` changes rows.
- Parameters are `?`. Never join values into the SQL text.
- `db.table(name)` builds the SQL: `where`, `orderBy`, `all`, `find`, `count`, `insert`, `update`, `delete`, `join` and `groupBy`. It is Elysium's ORM, so don't port an npm one.
- `db.migrate([...])` brings the tables up to date, one step at a time, and runs each step once.

```elysium
func main() {
    let db = sql.open("app.db")
    if db != nil {
        work(db)
    } else {
        print("can't open it: " + sql.lastError)
    }
}

func work(db: sql.Database) {
    db.migrate([
        "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, age INTEGER)"
    ])
    db.run("INSERT INTO users (name, age) VALUES (?, ?)", ["Ann", 31])
    db.table("users").insert({"name": "Bo", "age": 17})
    for row in db.query("SELECT name FROM users WHERE age > ?", [18]) ?? [] {
        print(row.name)
    }
    let adults = db.table("users").where("age", ">", 18).orderBy("name", "asc").all() ?? []
    print(adults.length)
    print(db.table("users").count())
}
```
