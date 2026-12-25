//! The ported Prism grammars, and the names a fence's info string may use.
//!
//! `clike`, `data`, `scripting` and `web` were ported by hand; every other
//! module, and this file, is written by `tools/prism-port/port.js` from
//! Prism 1.29.0's finished grammars. Re-run the script rather than
//! editing them.

pub mod abap;
pub mod actionscript;
pub mod ada;
pub mod apacheconf;
pub mod apl;
pub mod applescript;
pub mod arduino;
pub mod asm6502;
pub mod autohotkey;
pub mod autoit;
pub mod bash;
pub mod basic;
pub mod batch;
pub mod bison;
pub mod brainfuck;
pub mod bro;
pub mod c;
pub mod clike;
pub mod clojure;
pub mod cmake;
pub mod coffeescript;
pub mod cpp;
pub mod crystal;
pub mod csharp;
pub mod csp;
pub mod csv;
pub mod d;
pub mod dart;
pub mod data;
pub mod django;
pub mod dns_zone_file;
pub mod docker;
pub mod ebnf;
pub mod eiffel;
pub mod ejs;
pub mod elixir;
pub mod elm;
pub mod erb;
pub mod erlang;
pub mod etlua;
pub mod excel_formula;
pub mod fortran;
pub mod fsharp;
pub mod ftl;
pub mod gherkin;
pub mod git;
pub mod glsl;
pub mod gml;
pub mod graphql;
pub mod groovy;
pub mod handlebars;
pub mod haskell;
pub mod haxe;
pub mod hcl;
pub mod hlsl;
pub mod hpkp;
pub mod hsts;
pub mod ichigojam;
pub mod icon;
pub mod inform7;
pub mod io;
pub mod j;
pub mod java;
pub mod javascript;
pub mod jolie;
pub mod jq;
pub mod js_templates;
pub mod json5;
pub mod jsonp;
pub mod jsstacktrace;
pub mod jsx;
pub mod julia;
pub mod keyman;
pub mod kotlin;
pub mod latex;
pub mod latte;
pub mod less;
pub mod lilypond;
pub mod liquid;
pub mod lisp;
pub mod livescript;
pub mod llvm;
pub mod lolcode;
pub mod lua;
pub mod makefile;
pub mod markdown;
pub mod markup;
pub mod matlab;
pub mod mel;
pub mod mizar;
pub mod mongodb;
pub mod monkey;
pub mod moonscript;
pub mod n1ql;
pub mod n4js;
pub mod nand2tetris_hdl;
pub mod nasm;
pub mod neon;
pub mod nginx;
pub mod nim;
pub mod nix;
pub mod nsis;
pub mod objectivec;
pub mod ocaml;
pub mod opencl;
pub mod oz;
pub mod parigp;
pub mod parser;
pub mod pascal;
pub mod pascaligo;
pub mod pcaxis;
pub mod peoplecode;
pub mod perl;
pub mod php;
pub mod plsql;
pub mod powerquery;
pub mod powershell;
pub mod processing;
pub mod prolog;
pub mod properties;
pub mod protobuf;
pub mod pug;
pub mod puppet;
pub mod pure;
pub mod purebasic;
pub mod purescript;
pub mod q;
pub mod qml;
pub mod qore;
pub mod r;
pub mod racket;
pub mod reason;
pub mod regex;
pub mod renpy;
pub mod rip;
pub mod roboconf;
pub mod ruby;
pub mod sas;
pub mod sass;
pub mod scala;
pub mod scheme;
pub mod scripting;
pub mod scss;
pub mod shell_session;
pub mod smalltalk;
pub mod smarty;
pub mod solidity;
pub mod solution_file;
pub mod soy;
pub mod sparql;
pub mod splunk_spl;
pub mod sqf;
pub mod sql;
pub mod stan;
pub mod stylus;
pub mod swift;
pub mod systemd;
pub mod tap;
pub mod tcl;
pub mod templating;
pub mod textile;
pub mod tsx;
pub mod tt2;
pub mod twig;
pub mod typescript;
pub mod unrealscript;
pub mod vala;
pub mod vbnet;
pub mod verilog;
pub mod vhdl;
pub mod vim;
pub mod visual_basic;
pub mod wasm;
pub mod web;
pub mod wiki;
pub mod xml;
pub mod xojo;
pub mod xquery;
pub mod yang;
pub mod zig;

use crate::grammar::Grammar;

/// Every language this crate highlights, by the name Prism registers it
/// under, with the aliases Prism gives it — every other name
/// `Prism.languages` holds the same grammar under.
///
/// A fence whose language is not here renders plain, which is what Obsidian
/// does for a name Prism has no grammar for.
pub static LANGUAGES: &[(&str, &[&str], &Grammar)] = &[
    ("abap", &[], &abap::ABAP),
    ("actionscript", &[], &actionscript::ACTIONSCRIPT),
    ("ada", &[], &ada::ADA),
    ("apacheconf", &[], &apacheconf::APACHECONF),
    ("apl", &[], &apl::APL),
    ("applescript", &[], &applescript::APPLESCRIPT),
    ("arduino", &["ino"], &arduino::ARDUINO),
    ("asm6502", &[], &asm6502::ASM6502),
    ("autohotkey", &[], &autohotkey::AUTOHOTKEY),
    ("autoit", &[], &autoit::AUTOIT),
    ("bash", &["sh", "shell"], &bash::BASH),
    ("basic", &[], &basic::BASIC),
    ("batch", &[], &batch::BATCH),
    ("bison", &[], &bison::BISON),
    ("brainfuck", &[], &brainfuck::BRAINFUCK),
    ("bro", &[], &bro::BRO),
    ("c", &["cilk-c", "cilkc"], &c::C),
    ("clike", &[], &clike::CLIKE),
    ("clojure", &[], &clojure::CLOJURE),
    ("cmake", &[], &cmake::CMAKE),
    ("coffeescript", &["coffee"], &coffeescript::COFFEESCRIPT),
    ("cpp", &["cilk", "cilk-cpp", "cilkcpp"], &cpp::CPP),
    ("crystal", &[], &crystal::CRYSTAL),
    ("csharp", &["cs", "dotnet"], &csharp::CSHARP),
    ("csp", &[], &csp::CSP),
    ("css", &[], &web::CSS),
    ("csv", &[], &csv::CSV),
    ("d", &[], &d::D),
    ("dart", &[], &dart::DART),
    ("diff", &[], &data::DIFF),
    ("django", &["jinja2"], &django::DJANGO),
    (
        "dns-zone-file",
        &["dns-zone"],
        &dns_zone_file::DNS_ZONE_FILE,
    ),
    ("docker", &["dockerfile"], &docker::DOCKER),
    ("ebnf", &[], &ebnf::EBNF),
    ("eiffel", &[], &eiffel::EIFFEL),
    ("ejs", &["eta"], &ejs::EJS),
    ("elixir", &[], &elixir::ELIXIR),
    ("elm", &[], &elm::ELM),
    ("erb", &[], &erb::ERB),
    ("erlang", &[], &erlang::ERLANG),
    ("etlua", &[], &etlua::ETLUA),
    (
        "excel-formula",
        &["xls", "xlsx"],
        &excel_formula::EXCEL_FORMULA,
    ),
    ("fortran", &[], &fortran::FORTRAN),
    ("fsharp", &[], &fsharp::FSHARP),
    ("ftl", &[], &ftl::FTL),
    ("gherkin", &[], &gherkin::GHERKIN),
    ("git", &[], &git::GIT),
    ("glsl", &[], &glsl::GLSL),
    ("gml", &["gamemakerlanguage"], &gml::GML),
    ("go", &[], &clike::GO),
    ("graphql", &[], &graphql::GRAPHQL),
    ("groovy", &[], &groovy::GROOVY),
    ("handlebars", &["hbs", "mustache"], &handlebars::HANDLEBARS),
    ("haskell", &["hs"], &haskell::HASKELL),
    ("haxe", &[], &haxe::HAXE),
    ("hcl", &[], &hcl::HCL),
    ("hlsl", &[], &hlsl::HLSL),
    ("hpkp", &[], &hpkp::HPKP),
    ("hsts", &[], &hsts::HSTS),
    ("ichigojam", &[], &ichigojam::ICHIGOJAM),
    ("icon", &[], &icon::ICON),
    ("inform7", &[], &inform7::INFORM7),
    ("ini", &[], &data::INI),
    ("io", &[], &io::IO),
    ("j", &[], &j::J),
    ("java", &[], &java::JAVA),
    ("javascript", &["js"], &javascript::JAVASCRIPT),
    ("jolie", &[], &jolie::JOLIE),
    ("jq", &[], &jq::JQ),
    ("json", &["webmanifest"], &data::JSON),
    ("json5", &[], &json5::JSON5),
    ("jsonp", &[], &jsonp::JSONP),
    ("jsstacktrace", &[], &jsstacktrace::JSSTACKTRACE),
    ("jsx", &[], &jsx::JSX),
    ("julia", &[], &julia::JULIA),
    ("keyman", &[], &keyman::KEYMAN),
    ("kotlin", &["kt", "kts"], &kotlin::KOTLIN),
    ("latex", &["context", "tex"], &latex::LATEX),
    ("latte", &[], &latte::LATTE),
    ("less", &[], &less::LESS),
    ("lilypond", &["ly"], &lilypond::LILYPOND),
    ("liquid", &[], &liquid::LIQUID),
    ("lisp", &["elisp", "emacs", "emacs-lisp"], &lisp::LISP),
    ("livescript", &[], &livescript::LIVESCRIPT),
    ("llvm", &[], &llvm::LLVM),
    ("lolcode", &[], &lolcode::LOLCODE),
    ("lua", &[], &lua::LUA),
    ("makefile", &[], &makefile::MAKEFILE),
    ("markdown", &["md"], &markdown::MARKDOWN),
    ("markup", &["html", "mathml", "svg"], &markup::MARKUP),
    ("matlab", &[], &matlab::MATLAB),
    ("mel", &[], &mel::MEL),
    ("mizar", &[], &mizar::MIZAR),
    ("mongodb", &[], &mongodb::MONGODB),
    ("monkey", &[], &monkey::MONKEY),
    ("moonscript", &["moon"], &moonscript::MOONSCRIPT),
    ("n1ql", &[], &n1ql::N1QL),
    ("n4js", &["n4jsd"], &n4js::N4JS),
    ("nand2tetris-hdl", &[], &nand2tetris_hdl::NAND2TETRIS_HDL),
    ("nasm", &[], &nasm::NASM),
    ("neon", &[], &neon::NEON),
    ("nginx", &[], &nginx::NGINX),
    ("nim", &[], &nim::NIM),
    ("nix", &[], &nix::NIX),
    ("nsis", &[], &nsis::NSIS),
    ("objectivec", &["objc"], &objectivec::OBJECTIVEC),
    ("ocaml", &[], &ocaml::OCAML),
    ("opencl", &[], &opencl::OPENCL),
    ("oz", &[], &oz::OZ),
    ("parigp", &[], &parigp::PARIGP),
    ("parser", &[], &parser::PARSER),
    ("pascal", &["objectpascal"], &pascal::PASCAL),
    ("pascaligo", &[], &pascaligo::PASCALIGO),
    ("pcaxis", &["px"], &pcaxis::PCAXIS),
    ("peoplecode", &["pcode"], &peoplecode::PEOPLECODE),
    ("perl", &[], &perl::PERL),
    ("php", &[], &php::PHP),
    ("plsql", &[], &plsql::PLSQL),
    ("powerquery", &["mscript", "pq"], &powerquery::POWERQUERY),
    ("powershell", &[], &powershell::POWERSHELL),
    ("processing", &[], &processing::PROCESSING),
    ("prolog", &[], &prolog::PROLOG),
    ("properties", &[], &properties::PROPERTIES),
    ("protobuf", &[], &protobuf::PROTOBUF),
    ("pug", &[], &pug::PUG),
    ("puppet", &[], &puppet::PUPPET),
    ("pure", &[], &pure::PURE),
    ("purebasic", &["pbfasm"], &purebasic::PUREBASIC),
    ("purescript", &["purs"], &purescript::PURESCRIPT),
    ("python", &["py"], &scripting::PYTHON),
    ("q", &[], &q::Q),
    ("qml", &[], &qml::QML),
    ("qore", &[], &qore::QORE),
    ("r", &[], &r::R),
    ("racket", &["rkt"], &racket::RACKET),
    ("reason", &[], &reason::REASON),
    ("regex", &[], &regex::REGEX),
    ("renpy", &["rpy"], &renpy::RENPY),
    ("rip", &[], &rip::RIP),
    ("roboconf", &[], &roboconf::ROBOCONF),
    ("ruby", &["rb"], &ruby::RUBY),
    ("rust", &[], &scripting::RUST),
    ("sas", &[], &sas::SAS),
    ("sass", &[], &sass::SASS),
    ("scala", &[], &scala::SCALA),
    ("scheme", &[], &scheme::SCHEME),
    ("scss", &[], &scss::SCSS),
    (
        "shell-session",
        &["sh-session", "shellsession"],
        &shell_session::SHELL_SESSION,
    ),
    ("smalltalk", &[], &smalltalk::SMALLTALK),
    ("smarty", &[], &smarty::SMARTY),
    ("solidity", &["sol"], &solidity::SOLIDITY),
    ("solution-file", &["sln"], &solution_file::SOLUTION_FILE),
    ("soy", &[], &soy::SOY),
    ("sparql", &["rq"], &sparql::SPARQL),
    ("splunk-spl", &[], &splunk_spl::SPLUNK_SPL),
    ("sqf", &[], &sqf::SQF),
    ("sql", &[], &sql::SQL),
    ("stan", &[], &stan::STAN),
    ("stylus", &[], &stylus::STYLUS),
    ("swift", &[], &swift::SWIFT),
    ("systemd", &[], &systemd::SYSTEMD),
    ("tap", &[], &tap::TAP),
    ("tcl", &[], &tcl::TCL),
    ("textile", &[], &textile::TEXTILE),
    ("toml", &[], &data::TOML),
    ("tsx", &[], &tsx::TSX),
    ("tt2", &[], &tt2::TT2),
    ("twig", &[], &twig::TWIG),
    ("typescript", &["ts"], &typescript::TYPESCRIPT),
    (
        "unrealscript",
        &["uc", "uscript"],
        &unrealscript::UNREALSCRIPT,
    ),
    ("vala", &[], &vala::VALA),
    ("vbnet", &[], &vbnet::VBNET),
    ("verilog", &[], &verilog::VERILOG),
    ("vhdl", &[], &vhdl::VHDL),
    ("vim", &[], &vim::VIM),
    ("visual-basic", &["vb", "vba"], &visual_basic::VISUAL_BASIC),
    ("wasm", &[], &wasm::WASM),
    ("wiki", &[], &wiki::WIKI),
    ("xml", &["atom", "rss", "ssml"], &xml::XML),
    ("xojo", &[], &xojo::XOJO),
    ("xquery", &[], &xquery::XQUERY),
    ("yaml", &["yml"], &data::YAML),
    ("yang", &[], &yang::YANG),
    ("zig", &[], &zig::ZIG),
];

/// The grammar for a language name, or `None` when nothing is ported for
/// it. The name is matched as Obsidian resolves it: lowercased, and the
/// aliases count.
pub fn grammar(name: &str) -> Option<&'static Grammar> {
    resolve(name).map(|(_, g)| g)
}

/// The language a name resolves to: its id as Prism registers it, and its
/// grammar. A hook is keyed on the id — `jsx`'s runs for `jsx` and `tsx`
/// — so an alias has to be taken back to it.
pub fn resolve(name: &str) -> Option<(&'static str, &'static Grammar)> {
    let name = name.to_ascii_lowercase();
    LANGUAGES
        .iter()
        .find(|(id, aliases, _)| *id == name || aliases.contains(&name.as_str()))
        .map(|(id, _, g)| (*id, *g))
}
