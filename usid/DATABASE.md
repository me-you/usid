# Storing USIDs in PostgreSQL and MySQL

base62 USIDs are case-sensitive. To keep their sort order in a database, use a binary collation:

| Database | Column (USID-24, base62, no dots) |
|----------|-----------------------------------|
| PostgreSQL | `CHAR(24) COLLATE "C"` |
| MySQL / MariaDB | `CHAR(24) CHARACTER SET ascii COLLATE ascii_bin` |

Locale-aware collations such as PostgreSQL's `en_US` can sort USIDs out of creation order.
MySQL's default `utf8mb4_0900_ai_ci` also treats IDs that differ only in case as equal, which can
cause incorrect lookups and duplicate-key errors. ORMs typically create columns with the database or
table default unless told otherwise, so this page shows migration and schema examples for:

- [Prisma](#prisma) · [Drizzle](#drizzle) · [TypeORM](#typeorm) (TypeScript)
- [SeaORM](#seaorm) · [Diesel](#diesel) (Rust)

## Choosing a column type

- **Length.** The examples use the default format (USID-24, base62, no dots). For other formats,
  replace `24` with the encoded string length in the
  [format table](https://github.com/me-you/usid/tree/main/usid#format): USID-24 takes 26
  characters in base62 with dots and 42 in decimal without dots.
- **One format per column.** Store one length, one encoding and one separator style in a column.
  Mixing base62 and decimal, or dotted and undotted strings, breaks the byte-wise ordering
  guarantee and lets the same ID be stored as several different strings.
- **Foreign keys.** Give columns that hold a USID the same type, character set and collation as
  the referenced column. MySQL requires matching character sets and collations for string foreign
  keys. PostgreSQL can accept different deterministic collations, but each column keeps its own
  sort order.
- **Cannot change the collation?** Use the decimal format without dots (`Encoding::Decimal`,
  `usid -n`, `number: true` in JavaScript). It contains only ASCII digits and does not require
  case-sensitive comparison; in the tests below it sorted in creation order under the default
  collations. USID-24 then needs `CHAR(42)`; keep it in a character column so that leading zeros
  are preserved.

## Check an existing base62 column

### PostgreSQL

`collation_name` should be `C`. `NULL` means the column follows the database default; set
`COLLATE "C"` explicitly rather than relying on that default.

```sql
SELECT table_schema, table_name, column_name, collation_name
FROM information_schema.columns
WHERE table_schema = current_schema()
  AND table_name = 'users'
  AND column_name = 'id';
```

To set the collation:

```sql
ALTER TABLE users ALTER COLUMN id TYPE CHAR(24) COLLATE "C";
```

### MySQL

`collation_name` should be `ascii_bin` (or another `_bin` collation).

```sql
SELECT table_name, column_name, character_set_name, collation_name
FROM information_schema.columns
WHERE table_schema = DATABASE()
  AND table_name = 'users'
  AND column_name = 'id';
```

Before switching from a case-insensitive collation, check that existing foreign-key values match
their referenced IDs exactly, including case: a value that matched only case-insensitively stops
matching, and the foreign key cannot be recreated. Drop the affected foreign keys, change both
sides, then recreate them.

`MODIFY` replaces the whole column definition, so keep the column's other attributes (`NOT NULL`,
`DEFAULT`, `COMMENT`) in the statement:

```sql
ALTER TABLE users MODIFY id CHAR(24) CHARACTER SET ascii COLLATE ascii_bin NOT NULL;
```

## Prisma

The Prisma schema cannot set a column collation, so create the migration without applying it,
add the collation to the SQL, then apply it.

```prisma
model User {
  id   String  @id @db.Char(24)
  name String?

  @@map("users")
}
```

```sh
npx prisma migrate dev --create-only --name init
```

Edit the generated `prisma/migrations/<timestamp>_init/migration.sql`:

```sql
-- PostgreSQL
"id" CHAR(24) COLLATE "C" NOT NULL,

-- MySQL
`id` CHAR(24) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
```

```sh
npx prisma migrate dev
```

Review every later migration that adds, modifies or recreates a USID column (including foreign
keys) and keep the collation in it. Do not use `prisma db push` for these tables: it does not apply
the collation added to the migration SQL.

## Drizzle

Define the column type once with `customType` and use it for primary and foreign keys.

```ts
// PostgreSQL
import { customType, pgTable, text } from "drizzle-orm/pg-core";

export const usid = customType<{ data: string }>({
  dataType() {
    return 'char(24) collate "C"';
  },
});

export const users = pgTable("users", {
  id: usid("id").primaryKey(),
  name: text("name"),
});
```

```ts
// MySQL
import { customType, mysqlTable, text } from "drizzle-orm/mysql-core";

export const usid = customType<{ data: string }>({
  dataType() {
    return "char(24) character set ascii collate ascii_bin";
  },
});

export const users = mysqlTable("users", {
  id: usid("id").primaryKey(),
  name: text("name"),
});
```

```sh
npx drizzle-kit generate
npx drizzle-kit migrate
```

Use `generate` and `migrate`, not `drizzle-kit push`. With drizzle-kit 0.31, `push` found a
difference between the custom type and the live database every time and altered the column
again; on MySQL it also asked to **truncate the table** first.

## TypeORM

`collation` and `charset` are column options: `migration:generate` includes them in the generated
SQL, and `synchronize` applies them directly.

```ts
// PostgreSQL
@Entity("users")
export class User {
  @PrimaryColumn({ type: "char", length: 24, collation: "C" })
  id!: string;

  @Column({ type: "text", nullable: true })
  name!: string | null;
}
```

```ts
// MySQL
@PrimaryColumn({ type: "char", length: 24, charset: "ascii", collation: "ascii_bin" })
id!: string;
```

Declare foreign-key columns with the same options.

## SeaORM

Add the collation with `extra`. In MySQL, write only `COLLATE ascii_bin` (the character set
follows from it): `extra` is placed after `PRIMARY KEY`, where `CHARACTER SET` is not allowed.

Migration (`sea-orm-migration`):

```rust
use sea_orm_migration::{prelude::*, schema::*, sea_orm::DbBackend};

async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    let collate = match manager.get_database_backend() {
        DbBackend::Postgres => r#"COLLATE "C""#,
        DbBackend::MySql => "COLLATE ascii_bin",
        _ => "",
    };
    manager
        .create_table(
            Table::create()
                .table("users")
                .if_not_exists()
                .col(char_len("id", 24).primary_key().extra(collate))
                .col(text_null("name"))
                .to_owned(),
        )
        .await
}
```

Entity (also used by schema sync and `create_table_from_entity`):

```rust
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "users")]
pub struct Model {
    // PostgreSQL; for MySQL use extra = "COLLATE ascii_bin"
    #[sea_orm(primary_key, auto_increment = false, column_type = "Char(Some(24))", extra = "COLLATE \"C\"")]
    pub id: String,
    #[sea_orm(column_type = "Text")]
    pub name: Option<String>,
}
```

## Diesel

Diesel migrations are plain SQL, so write the collation in `up.sql`:

```sh
diesel migration generate create_users
```

```sql
-- up.sql (PostgreSQL)
CREATE TABLE users (
    id CHAR(24) COLLATE "C" PRIMARY KEY,
    name TEXT
);

-- up.sql (MySQL)
CREATE TABLE users (
    id CHAR(24) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
    name TEXT
);
```

The generated `schema.rs` maps the column to `Bpchar` (PostgreSQL) or `Char` (MySQL), both
read as `String`.

## Tested with

PostgreSQL 16 (database created with ICU locale `en-US`) and MySQL 8.0 (server default
`utf8mb4_0900_ai_ci`), using drizzle-orm 0.45 / drizzle-kit 0.31, TypeORM 1.1, SeaORM 2.0,
Diesel 2.4, and the Prisma 7 migration SQL shown above.

Every base62 column created this way passed the following tests:

- 3,000 USID-24 values generated sequentially by one generator and inserted in random order were
  returned in generation order by `ORDER BY id`.
- Boundary values sorted as `…9…` < `…A…` < `…Z…` < `…a…`.
- Two IDs that differ only in case (`…A` and `…a`) were stored as separate rows, and each lookup
  returned only the matching row.

With the default collations, both databases failed the ordering tests. MySQL also treated IDs that
differ only in case as equal.

Decimal USID-24 values in `CHAR(42)` sorted in generation order under the default collations on
both databases.
