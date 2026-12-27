use super::*;

// Versioned with the 0.18.2 core libraries accepted by hydra-eval.
pub fn pin(name: &str) -> R<&'static str> {
    Ok(match name {
        "hydra.core.lib.regex" => {
            "927e02727801d86e5186f7ed7e4eb48cd3b06435b8383c4e2e0b2ea544a1a713"
        }
        "hydra.core.lib.math" => "c32dc50dc0247eb7b6191c9cc402fb3f3e4b3ac636c3018c21cea45278663318",
        "hydra.core.lib.maps" => "647babb4651610f397a21ea13d5ae9f42673fd210776586dfe798adf97893fc4",
        "hydra.core.lib.sets" => "1aeaf726fea183ce1c697ab2b642ab8404cc447d6147a8fb23fe90f5b47bd3d8",
        "hydra.core.lib.literals" => {
            "39a3a175709c8c388b16e794907b9bf6347de1d5807d663d66c052527c3ad9aa"
        }
        "hydra.core.lib.optionals" => {
            "3d3563ddc16c6ae21303b45bffc80442f7c2865826acd3bc4a8106e19a7f35eb"
        }
        "hydra.core.lib.strings" => {
            "bc6f9d235a3b68195fb616c69b96dcf3d787959c521c71941a3d699f3459b8d9"
        }
        "hydra.core.lib.equality" => {
            "8c4bd7b27c6df2f66f653e181914330d94eff85611f32e411069657c808bab4a"
        }
        "hydra.core.lib.ordering" => {
            "c2abd708ea4305926d057bb048ff6e13992d1b71f9768401ee44a0f86db64f14"
        }
        "hydra.core.lib.eithers" => {
            "8cd8287ee111bb45b8f35b31aa860b4df4f2c4396c174584f92e8452a0a143f5"
        }
        "hydra.core.lib.lists" => {
            "050227426135c00becd6cd17c153765e3018087c7db99566406f2b4ca167f854"
        }
        "hydra.core.lib.logic" => {
            "bba22017e26789ce59d43ea573737140903a786ad0cd164affbc1581a108f11e"
        }
        "hydra.core.lib.pairs" => {
            "5184b8f8d6bd0e4b4a98db36b8939984e725fba41b0c0f2b771cd2ad389b5dda"
        }
        _ => return Err(format!("unsupported library {name}")),
    })
}

// n accepts integers, r also accepts binary64, a through d are unconstrained.
pub fn scheme(name: &str) -> Option<&'static str> {
    Some(match name.strip_prefix("hydra.core.lib.")? {
        "regex.matches" => "string→string→boolean",
        "literals.parseInt32" => "string→optional<int32>",
        "literals.printBoolean" => "boolean→string",
        "literals.printString" => "string→string",
        "optionals.mapOptional" => "(a→optional<b>)→list<a>→list<b>",
        "maps.difference" => "map<a,b>→map<a,c>→map<a,b>",
        "maps.singleton" => "a→b→map<a,b>",
        "lists.group" => "list<a>→list<list<a>>",
        "lists.uncons" => "list<a>→optional<(a,list<a>)>",
        "lists.span" => "(a→boolean)→list<a>→(list<a>,list<a>)",
        "lists.partition" => "(a→boolean)→list<a>→(list<a>,list<a>)",
        "math.signum" => "n→n",
        "math.odd" | "math.even" => "n→boolean",
        "maps.alter" => "(optional<b>→optional<b>)→a→map<a,b>→map<a,b>",
        "maps.map" => "(b→c)→map<a,b>→map<a,c>",
        "maps.filter" => "(b→boolean)→map<a,b>→map<a,b>",
        "maps.isEmpty" => "map<a,b>→boolean",
        "sets.isEmpty" => "set<a>→boolean",
        "sets.difference" => "set<a>→set<a>→set<a>",
        "sets.empty" => "set<a>",
        "sets.insert" => "a→set<a>→set<a>",
        "sets.delete" => "a→set<a>→set<a>",
        "sets.singleton" => "a→set<a>",
        "lists.intersperse" => "a→list<a>→list<a>",
        "sets.union" => "set<a>→set<a>→set<a>",
        "sets.size" => "set<a>→int32",
        "eithers.bimap" => "(a→c)→(b→d)→either<a,b>→either<c,d>",
        "optionals.apply" => "optional<a→b>→optional<a>→optional<b>",
        "math.add" | "math.sub" | "math.mul" => "n→n→n",
        "math.abs" => "r→r",
        "math.negate" => "n→n",
        "math.addFloat64" | "math.subFloat64" | "math.mulFloat64" | "math.divide" | "math.pow" => {
            "float64→float64→float64"
        }
        "math.floor" | "math.truncate" => "float64→float64",
        "literals.parseFloat64" => "string→optional<float64>",
        "literals.base64ToBinary" => "string→binary",
        "literals.binaryToBase64" => "binary→string",
        "literals.bigintToDecimal" => "bigint→decimal",
        "literals.decimalToFloat64" => "decimal→float64",
        "literals.float64ToDecimal" => "float64→decimal",
        "literals.decimalToBigint" => "decimal→bigint",
        "math.div" | "math.mod" | "math.rem" => "n→n→optional<n>",
        "math.range" => "int32→int32→list<int32>",
        "ordering.max" | "ordering.min" => "a→a→a",
        "equality.equal" | "ordering.lt" | "ordering.lte" | "ordering.gt" | "ordering.gte" => {
            "a→a→boolean"
        }
        "logic.and" | "logic.or" => "boolean→boolean→boolean",
        "logic.not" => "boolean→boolean",
        "logic.ifElse" => "boolean→a→a→a",
        "pairs.pair" => "a→b→(a,b)",
        "pairs.first" => "(a,b)→a",
        "pairs.second" => "(a,b)→b",
        "lists.map" => "(a→b)→list<a>→list<b>",
        "lists.foldl" => "(a→b→a)→a→list<b>→a",
        "lists.foldr" => "(a→b→b)→b→list<a>→b",
        "lists.zip" => "list<a>→list<b>→list<(a,b)>",
        "lists.zipWith" => "(a→b→c)→list<a>→list<b>→list<c>",
        "lists.filter" | "lists.dropWhile" => "(a→boolean)→list<a>→list<a>",
        "lists.sortBy" => "(a→b)→list<a>→list<a>",
        "lists.sort" | "lists.reverse" | "lists.distinct" => "list<a>→list<a>",
        "lists.bind" => "list<a>→(a→list<b>)→list<b>",
        "lists.at" => "int32→list<a>→optional<a>",
        "lists.find" => "(a→boolean)→list<a>→optional<a>",
        "lists.head" | "lists.last" => "list<a>→optional<a>",
        "lists.init" => "list<a>→optional<list<a>>",
        "lists.take" | "lists.drop" => "int32→list<a>→list<a>",
        "lists.replicate" => "int32→a→list<a>",
        "lists.length" => "list<a>→int32",
        "lists.isEmpty" => "list<a>→boolean",
        "lists.member" => "a→list<a>→boolean",
        "lists.cons" => "a→list<a>→list<a>",
        "lists.concat" => "list<list<a>>→list<a>",
        "lists.concat2" => "list<a>→list<a>→list<a>",
        "literals.parseInt64" => "string→optional<int64>",
        "literals.printInt32" => "int32→string",
        "literals.printInt64" => "int64→string",
        "literals.printBigint" => "bigint→string",
        "literals.int64ToBigint" => "int64→bigint",
        "literals.int32ToBigint" => "int32→bigint",
        "literals.bigintToInt32" => "bigint→int32",
        "literals.bigintToInt64" => "bigint→int64",
        "strings.concat" => "list<string>→string",
        "strings.concat2" => "string→string→string",
        "strings.join" => "string→list<string>→string",
        "strings.splitOn" => "string→string→list<string>",
        "strings.toList" => "string→list<int32>",
        "strings.fromList" => "list<int32>→string",
        "strings.length" => "string→int32",
        "strings.isEmpty" => "string→boolean",
        "strings.toLower" | "strings.toUpper" => "string→string",
        "optionals.map" => "(a→b)→optional<a>→optional<b>",
        "optionals.bind" => "optional<a>→(a→optional<b>)→optional<b>",
        "optionals.match" => "optional<a>→b→(a→b)→b",
        "optionals.isGiven" | "optionals.isNone" => "optional<a>→boolean",
        "optionals.withDefault" => "a→optional<a>→a",
        "optionals.givens" => "list<optional<a>>→list<a>",
        "optionals.toList" => "optional<a>→list<a>",
        "eithers.either" => "(a→c)→(b→c)→either<a,b>→c",
        "eithers.bind" => "either<a,b>→(b→either<a,c>)→either<a,c>",
        "eithers.map" => "(b→c)→either<a,b>→either<a,c>",
        "eithers.mapList" => "(b→either<a,c>)→list<b>→either<a,list<c>>",
        "eithers.isLeft" | "eithers.isRight" => "either<a,b>→boolean",
        "maps.empty" => "map<a,b>",
        "maps.insert" => "a→b→map<a,b>→map<a,b>",
        "maps.delete" => "a→map<a,b>→map<a,b>",
        "maps.size" => "map<a,b>→int32",
        "maps.keys" => "map<a,b>→list<a>",
        "maps.elems" => "map<a,b>→list<b>",
        "maps.lookup" => "a→map<a,b>→optional<b>",
        "maps.findWithDefault" => "b→a→map<a,b>→b",
        "maps.union" => "map<a,b>→map<a,b>→map<a,b>",
        "maps.member" => "a→map<a,b>→boolean",
        "maps.fromList" => "list<(a,b)>→map<a,b>",
        "maps.toList" => "map<a,b>→list<(a,b)>",
        "sets.toList" => "set<a>→list<a>",
        "sets.fromList" => "list<a>→set<a>",
        "sets.member" => "a→set<a>→boolean",
        _ => return None,
    })
}
