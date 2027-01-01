//! N1QL.
//!
//! Ported from Prism 1.29.0's `prism-n1ql.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, Grammar, GR};

pub static N1QL: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"/\*[\s\S]*?(?:$|\*/)|--.*"], GR)]),
    e(
        "string",
        &[pf(&[r#"(["'])(?:\\[\s\S]|(?!\1)[^\\]|\1\1)*\1"#], GR)],
    ),
    e("identifier", &[pf(&[r"`(?:\\[\s\S]|[^\\`]|``)*`"], GR)]),
    e("parameter", &[p(&[r"\$[\w.]+"])]),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:ADVISE|ALL|ALTER|ANALYZE|AS|ASC|AT|BEGIN|BINARY|BOOLEAN|BREAK|BUCKET|BUILD|BY|",
            r"CALL|CAST|CLUSTER|COLLATE|COLLECTION|COMMIT|COMMITTED|CONNECT|CONTINUE|CORRELATE|",
            r"CORRELATED|COVER|CREATE|CURRENT|DATABASE|DATASET|DATASTORE|DECLARE|DECREMENT|DELETE|",
            r"DERIVED|DESC|DESCRIBE|DISTINCT|DO|DROP|EACH|ELEMENT|EXCEPT|EXCLUDE|EXECUTE|EXPLAIN|FETCH|",
            r"FILTER|FLATTEN|FLUSH|FOLLOWING|FOR|FORCE|FROM|FTS|FUNCTION|GOLANG|GRANT|GROUP|GROUPS|GSI|",
            r"HASH|HAVING|IF|IGNORE|ILIKE|INCLUDE|INCREMENT|INDEX|INFER|INLINE|INNER|INSERT|INTERSECT|",
            r"INTO|IS|ISOLATION|JAVASCRIPT|JOIN|KEY|KEYS|KEYSPACE|KNOWN|LANGUAGE|LAST|LEFT|LET|LETTING|",
            r"LEVEL|LIMIT|LSM|MAP|MAPPING|MATCHED|MATERIALIZED|MERGE|MINUS|MISSING|NAMESPACE|NEST|NL|NO|",
            r"NTH_VALUE|NULL|NULLS|NUMBER|OBJECT|OFFSET|ON|OPTION|OPTIONS|ORDER|OTHERS|OUTER|OVER|PARSE|",
            r"PARTITION|PASSWORD|PATH|POOL|PRECEDING|PREPARE|PRIMARY|PRIVATE|PRIVILEGE|PROBE|PROCEDURE|",
            r"PUBLIC|RANGE|RAW|REALM|REDUCE|RENAME|RESPECT|RETURN|RETURNING|REVOKE|RIGHT|ROLE|ROLLBACK|",
            r"ROW|ROWS|SATISFIES|SAVEPOINT|SCHEMA|SCOPE|SELECT|SELF|SEMI|SET|SHOW|SOME|START|STATISTICS|",
            r"STRING|SYSTEM|TIES|TO|TRAN|TRANSACTION|TRIGGER|TRUNCATE|UNBOUNDED|UNDER|UNION|UNIQUE|",
            r"UNKNOWN|UNNEST|UNSET|UPDATE|UPSERT|USE|USER|USING|VALIDATE|VALUE|VALUES|VIA|VIEW|WHERE|",
            r"WHILE|WINDOW|WITH|WORK|XOR)\b",
        ])],
    ),
    e("function", &[p(&[r"(?i)\b[a-z_]\w*(?=\s*\()"])]),
    e("boolean", &[p(&[r"(?i)\b(?:FALSE|TRUE)\b"])]),
    e(
        "number",
        &[p(&[
            r"(?i)(?:\b\d+\.|\B\.)\d+e[+\-]?\d+\b|\b\d+(?:\.\d*)?|\B\.\d+\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"(?i)[-+*/%]|!=|==?|\|\||<[>=]?|>=?|\b(?:AND|ANY|ARRAY|BETWEEN|CASE|ELSE|END|EVERY|EXISTS|",
            r"FIRST|IN|LIKE|NOT|OR|THEN|VALUED|WHEN|WITHIN)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[;\[\](),.{}:]"])]),
]);
