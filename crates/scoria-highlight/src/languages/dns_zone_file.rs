//! DNS zone file (`dns-zone`).
//!
//! Ported from Prism 1.29.0's `prism-dns-zone-file.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static DNS_ZONE_FILE: Grammar = Grammar::new(&[
    e("comment", &[p(&[r";.*"])]),
    e("string", &[pf(&[r#""(?:\\.|[^"\\\r\n])*""#], GR)]),
    e(
        "variable",
        &[
            pf(&[r"(?m)(^\$ORIGIN[ \t]+)\S+"], LB),
            pf(&[r"(^|\s)@(?=\s|$)"], LB),
        ],
    ),
    e("keyword", &[p(&[r"(?m)^\$(?:INCLUDE|ORIGIN|TTL)(?=\s|$)"])]),
    e(
        "class",
        &[pa(&[r"(^|\s)(?:CH|CS|HS|IN)(?=\s|$)"], LB, &["keyword"])],
    ),
    e(
        "type",
        &[pa(
            &[
                r"(^|\s)(?:A|A6|AAAA|AFSDB|APL|ATMA|CAA|CDNSKEY|CDS|CERT|CNAME|DHCID|DLV|DNAME|DNSKEY|DS|EID|",
                r"GID|GPOS|HINFO|HIP|IPSECKEY|ISDN|KEY|KX|LOC|MAILA|MAILB|MB|MD|MF|MG|MINFO|MR|MX|NAPTR|NB|",
                r"NBSTAT|NIMLOC|NINFO|NS|NSAP|NSAP-PTR|NSEC|NSEC3|NSEC3PARAM|NULL|NXT|OPENPGPKEY|PTR|PX|RKEY|",
                r"RP|RRSIG|RT|SIG|SINK|SMIMEA|SOA|SPF|SRV|SSHFP|TA|TKEY|TLSA|TSIG|TXT|UID|UINFO|UNSPEC|URI|",
                r"WKS|X25)(?=\s|$)",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e("punctuation", &[p(&[r"[()]"])]),
]);
