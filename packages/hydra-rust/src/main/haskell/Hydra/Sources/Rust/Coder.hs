{-# LANGUAGE ScopedTypeVariables #-}

-- | Rust code generator in Hydra DSL.
-- This module provides DSL versions of Rust code generation functions.
-- Type definitions are mapped to structs/enums/newtypes; term definitions are mapped to functions.

module Hydra.Sources.Rust.Coder where

-- Standard imports for term-level sources outside of the kernel
import Hydra.Kernel
import Hydra.Core.File (_FileExtension)
import           Hydra.Core.Overlay.Haskell.Bootstrap (unqualifiedDep, descriptionMetadata)
import Hydra.Core.Overlay.Haskell.Libraries
import qualified Hydra.Core.Dsl.Lib.Strings                as Strings
import           Hydra.Core.Overlay.Haskell.Dsl.Phantoms                   as Phantoms
import qualified Hydra.Core.Dsl.Lib.Eithers                as Eithers
import qualified Hydra.Core.Dsl.Lib.Equality               as Equality
import qualified Hydra.Core.Dsl.Lib.Lists                  as Lists
import qualified Hydra.Core.Dsl.Lib.Logic                  as Logic
import qualified Hydra.Core.Dsl.Lib.Maps                   as Maps
import qualified Hydra.Core.Dsl.Lib.Math                   as Math
import qualified Hydra.Core.Dsl.Lib.Optionals                 as Optionals
import qualified Hydra.Core.Dsl.Lib.Ordering               as Ordering
import qualified Hydra.Core.Dsl.Lib.Pairs                  as Pairs
import qualified Hydra.Core.Dsl.Lib.Literals               as Literals
import qualified Hydra.Core.Dsl.Lib.Sets                   as Sets
import qualified Hydra.Core.Dsl.Coders                     as Coders
import qualified Hydra.Core.Overlay.Haskell.Dsl.Meta.Core                       as Core
import qualified Hydra.Core.Dsl.Errors                      as Error
import qualified Hydra.Core.Dsl.Packaging                     as Packaging
import qualified Hydra.Core.Dsl.Util                       as Util
import qualified Hydra.Sources.Kernel.Terms.Arity          as Arity
import qualified Hydra.Sources.Kernel.Terms.Formatting     as Formatting
import qualified Hydra.Sources.Kernel.Terms.Hoisting       as Hoisting
import qualified Hydra.Sources.Kernel.Terms.Names          as Names
import qualified Hydra.Sources.Kernel.Terms.Predicates     as Predicates
import qualified Hydra.Sources.Kernel.Terms.Scoping        as Scoping
import qualified Hydra.Sources.Kernel.Terms.Strip          as Strip
import qualified Hydra.Sources.Kernel.Terms.Substitution   as Substitution
import qualified Hydra.Sources.Kernel.Terms.Variables      as Variables
import qualified Hydra.Sources.Kernel.Terms.Environment   as Environment
import qualified Hydra.Sources.Kernel.Terms.Serialization  as SerializationSource
import qualified Hydra.Sources.Kernel.Terms.Sorting        as Sorting
import qualified Hydra.Sources.Kernel.Types.All            as KernelTypes
import qualified Hydra.Sources.Kernel.Terms.Lexical        as Lexical
import           Prelude hiding ((++))
import qualified Data.Int                                  as I
import qualified Data.List                                 as L
import qualified Data.Map                                  as M
import qualified Data.Set                                  as S
import qualified Data.Maybe                                as Y

-- Additional imports for Rust AST
import qualified Hydra.Rust.Syntax as R
import qualified Hydra.Sources.Rust.Syntax as RustSyntax
import qualified Hydra.Sources.Rust.Serde as RustSerdeSource
import qualified Hydra.Sources.Rust.Language as RustLanguageSource

ns :: ModuleName
ns = ModuleName "hydra.rust.coder"

module_ :: Module
module_ = Module {
            moduleName = ns,
            moduleDefinitions = definitions,
            moduleDependencies = unqualifiedDep <$> [ModuleName "hydra.core.arity", ModuleName "hydra.core.environment", ModuleName "hydra.core.errors", ModuleName "hydra.core.file", ModuleName "hydra.core.formatting", ModuleName "hydra.core.graph", ModuleName "hydra.core.hoisting", ModuleName "hydra.core.lib.eithers", ModuleName "hydra.core.lib.equality", ModuleName "hydra.core.lib.lists", ModuleName "hydra.core.lib.literals", ModuleName "hydra.core.lib.logic", ModuleName "hydra.core.lib.maps", ModuleName "hydra.core.lib.math", ModuleName "hydra.core.lib.optionals", ModuleName "hydra.core.lib.ordering", ModuleName "hydra.core.lib.pairs", ModuleName "hydra.core.lib.sets", ModuleName "hydra.core.lib.strings", ModuleName "hydra.core.model", ModuleName "hydra.core.names", ModuleName "hydra.core.packaging", ModuleName "hydra.core.predicates", ModuleName "hydra.core.scoping", ModuleName "hydra.core.serialization", ModuleName "hydra.core.sorting", ModuleName "hydra.core.strip", ModuleName "hydra.core.substitution", ModuleName "hydra.core.typing", ModuleName "hydra.core.util", ModuleName "hydra.core.variables", ModuleName "hydra.rust.language", ModuleName "hydra.rust.serde", ModuleName "hydra.rust.syntax"],
            moduleMetadata = descriptionMetadata (Just "Rust code generator: converts Hydra type and term modules to Rust source code")}
  where
    definitions = [
      toDefinition applicationSpine,
      toDefinition applyTerm,
      toDefinition applyTypes,
      toDefinition boxedFields,
      toDefinition directTypeNames,
      toDefinition eliminatorDomain,
      toDefinition encodeApplication,
      toDefinition encodeArguments,
      toDefinition encodeCalls,
      toDefinition encodeEnumVariant,
      toDefinition encodeFieldType,
      toDefinition encodeLambda,
      toDefinition encodeLet,
      toDefinition encodeLiteral,
      toDefinition encodeLiteralType,
      toDefinition encodeMatch,
      toDefinition encodePlace,
      toDefinition encodeReference,
      toDefinition encodeStructField,
      toDefinition encodeTerm,
      toDefinition encodeTermDefinition,
      toDefinition encodeType,
      toDefinition encodeTypeDefinition,
      toDefinition encodeTypeReference,
      toDefinition etaExpand,
      toDefinition fieldKey,
      toDefinition functionParts,
      toDefinition globalTypeScheme,
      toDefinition hoistTermDefinition,
      toDefinition isCheapTerm,
      toDefinition isLocalName,
      toDefinition isUnitVariantType,
      toDefinition lazyParameters,
      toDefinition localNamesIn,
      toDefinition moduleToRust,
      toDefinition phantomParameters,
      toDefinition phantomType,
      toDefinition reachableLocals,
      toDefinition requireVariantType,
      toDefinition runtimeTypes,
      toDefinition rustApply1,
      toDefinition rustBlock,
      toDefinition rustCall,
      toDefinition rustCapture,
      toDefinition rustClassTraits,
      toDefinition rustClone,
      toDefinition rustClosure,
      toDefinition rustConstructorPath,
      toDefinition rustExprPath,
      toDefinition rustExprPathWith,
      toDefinition rustFieldName,
      toDefinition rustGenericType,
      toDefinition rustIdent,
      toDefinition rustIdentPattern,
      toDefinition rustIf,
      toDefinition rustKeywords,
      toDefinition rustLetStatement,
      toDefinition rustLocalName,
      toDefinition rustMethodCall,
      toDefinition rustModulePath,
      toDefinition rustOperand,
      toDefinition rustPath,
      toDefinition rustPhantoms,
      toDefinition rustRtPath,
      toDefinition rustRtType,
      toDefinition rustSegment,
      toDefinition rustStore,
      toDefinition rustTermPath,
      toDefinition rustTypeName,
      toDefinition rustTypeParameter,
      toDefinition rustTypePath,
      toDefinition rustUnbox,
      toDefinition rustUnit,
      toDefinition rustUnreachableArm,
      toDefinition rustVariantPath,
      toDefinition sortBindings,
      toDefinition splitForalls,
      toDefinition splitTypeApplication,
      toDefinition standardDerives,
      toDefinition typeArguments,
      toDefinition typeParameterCount,
      toDefinition unionFields,
      toDefinition wrappedField]

-- =============================================================================
-- Standard derives
-- =============================================================================

def :: String -> TypedTerm a -> TypedTermDefinition a
def = definitionInModule module_

-- | The parameters bound by the leading foralls of a type, and the type which they enclose
splitForalls :: TypedTermDefinition (Type -> ([Name], Type))
splitForalls = def "splitForalls" $
  doc "The parameters bound by the leading foralls of a type, outermost first, and the type which they enclose" $
  lambda "t" $
    match _Type (Strip.deannotateType @@ var "t") (Just $
        pair (list ([] :: [TypedTerm Name])) (Strip.deannotateType @@ var "t"))
      [_Type_forall>>: lambda "fa" $
        "rest" <~ (splitForalls @@ Core.forallTypeBody (var "fa")) $
        pair (Lists.cons (Core.forallTypeParameter (var "fa")) (Pairs.first (var "rest"))) (Pairs.second (var "rest"))]

-- | The head of a type application, and its arguments
splitTypeApplication :: TypedTermDefinition (Type -> [Type] -> (Type, [Type]))
splitTypeApplication = def "splitTypeApplication" $
  doc "The head of a type application, and its arguments in order, followed by any given ones" $
  lambda "t" $ lambda "args" $
    match _Type (Strip.deannotateType @@ var "t") (Just $
        pair (Strip.deannotateType @@ var "t") (var "args"))
      [_Type_application>>: lambda "at" $
        splitTypeApplication @@ Core.applicationTypeFunction (var "at")
          @@ Lists.cons (Core.applicationTypeArgument (var "at")) (var "args")]

-- | Encode a Hydra union field as a Rust enum variant
encodeEnumVariant :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Name -> FieldType -> Either Error R.EnumVariant)
encodeEnumVariant = def "encodeEnumVariant" $
  doc "Encode a Hydra union field as a Rust enum variant" $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "tname" $ lambda "ft" $
    "fname" <~ (project _FieldType _FieldType_name @@ var "ft") $
    "ftyp" <~ (project _FieldType _FieldType_type @@ var "ft") $
    "dtyp" <~ (Strip.deannotateType @@ var "ftyp") $
    "variant" <~ (lambda "body" $
         record R._EnumVariant
           [
             R._EnumVariant_name>>: rustIdent @@ (Formatting.capitalize @@ (unwrap _Name @@ var "fname")),
             R._EnumVariant_body>>: var "body",
             R._EnumVariant_doc>>: nothing]) $
    Logic.ifElse
      (isUnitVariantType @@ var "dtyp")
      (right (var "variant" @@ (injectUnit R._EnumVariantBody R._EnumVariantBody_unit)))
      (match _Type
         (var "dtyp")
         (Just
            (Eithers.map
               (lambda "sftyp" $
                  var "variant" @@ (inject R._EnumVariantBody R._EnumVariantBody_tuple (list [var "sftyp"])))
               (encodeFieldType
                  @@ var "cx"
                  @@ var "g"
                  @@ var "boxed"
                  @@ var "tname"
                  @@ var "fname"
                  @@ var "ftyp")))
         [
           _Type_record>>:
             lambda "rt" $
               Eithers.map
                 (lambda "sfields" $
                    var "variant" @@ (inject R._EnumVariantBody R._EnumVariantBody_struct (var "sfields")))
                 (Eithers.mapList
                    (encodeStructField
                       @@ var "cx"
                       @@ var "g"
                       @@ var "boxed"
                       @@ (fieldKey @@ var "tname" @@ var "fname"))
                    (var "rt"))])

-- =============================================================================
-- Type definition encoding
-- =============================================================================

-- | Encode a Hydra literal as a Rust expression. The numbers which Rust has no literals for, and binary values, are given as text.
encodeLiteral :: TypedTermDefinition (Literal -> Either Error R.Expression)
encodeLiteral = def "encodeLiteral" $
  doc "Encode a Hydra literal as a Rust expression. The numbers which Rust has no literals for, and binary values, are given as text." $
  lambda "lit" $
    "quoted" <~ (lambda "s" $ inject R._Expression R._Expression_literal (inject R._Literal R._Literal_string (var "s"))) $
    "fromText" <~ (lambda "name" $ lambda "text" $
         right
           (rustCall
              @@ (rustRtPath @@ var "name" @@ list ([] :: [TypedTerm R.Type]))
              @@ (list [var "quoted" @@ var "text"]))) $
    match _Literal
      (var "lit")
      Nothing
      [
        _Literal_binary>>:
          lambda "b" $ var "fromText" @@ string "binary" @@ (Literals.binaryToBase64 (var "b")),
        _Literal_decimal>>:
          lambda "d" $ var "fromText" @@ string "decimal" @@ (Literals.printDecimal (var "d")),
        _Literal_boolean>>:
          lambda "b" $
            right (inject R._Expression R._Expression_literal (inject R._Literal R._Literal_bool (var "b"))),
        _Literal_string>>:
          lambda "s" $
            right
              (rustCall
                 @@ (rustExprPathWith
                       @@ list [string "hydra_rt", string "Str"]
                       @@ string "from"
                       @@ list ([] :: [TypedTerm R.Type]))
                 @@ (list [var "quoted" @@ var "s"])),
        _Literal_float>>:
          lambda "fv" $
            match _FloatValue
              (var "fv")
              Nothing
              [
                _FloatValue_float32>>:
                  lambda "f" $ var "fromText" @@ string "float32" @@ (Literals.printFloat32 (var "f")),
                _FloatValue_float64>>:
                  lambda "f" $ var "fromText" @@ string "float64" @@ (Literals.printFloat64 (var "f"))],
        _Literal_integer>>:
          lambda "iv" $
            match _IntegerValue
              (var "iv")
              Nothing
              [
                _IntegerValue_int8>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.int8ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "i8")]))),
                _IntegerValue_int16>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.int16ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "i16")]))),
                _IntegerValue_int32>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.int32ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "i32")]))),
                _IntegerValue_int64>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.int64ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "i64")]))),
                _IntegerValue_uint8>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.uint8ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "u8")]))),
                _IntegerValue_uint16>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.uint16ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "u16")]))),
                _IntegerValue_uint32>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.uint32ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "u32")]))),
                _IntegerValue_uint64>>:
                  lambda "i" $
                    right
                      (inject R._Expression R._Expression_literal
                         (inject R._Literal R._Literal_integer
                            (record R._IntegerLiteral
                               [
                                 R._IntegerLiteral_value>>: Literals.uint64ToBigint (var "i"),
                                 R._IntegerLiteral_suffix>>: just (string "u64")]))),
                _IntegerValue_bigint>>:
                  lambda "i" $ var "fromText" @@ string "bigint" @@ (Literals.printBigint (var "i"))]]

-- =============================================================================
-- Type encoding
-- =============================================================================

-- | Encode a Hydra literal type as a Rust type
encodeLiteralType :: TypedTermDefinition (LiteralType -> Either Error R.Type)
encodeLiteralType = def "encodeLiteralType" $
  doc "Encode a Hydra literal type as a Rust type" $
  lambda "lt" $
    match _LiteralType
      (var "lt")
      Nothing
      [
        _LiteralType_binary>>:
          lambda "_" $ right (rustRtType @@ string "List" @@ (list [rustPath @@ string "u8"])),
        _LiteralType_boolean>>: lambda "_" $ right (rustPath @@ string "bool"),
        _LiteralType_decimal>>:
          lambda "_" $ right (rustRtType @@ string "Decimal" @@ list ([] :: [TypedTerm R.Type])),
        _LiteralType_float>>:
          lambda "ft" $
            match _FloatType
              (var "ft")
              Nothing
              [
                _FloatType_float32>>:
                  lambda "_" $ right (rustRtType @@ string "F32" @@ list ([] :: [TypedTerm R.Type])),
                _FloatType_float64>>:
                  lambda "_" $ right (rustRtType @@ string "F64" @@ list ([] :: [TypedTerm R.Type]))],
        _LiteralType_integer>>:
          lambda "it" $
            match _IntegerType
              (var "it")
              Nothing
              [
                _IntegerType_bigint>>:
                  lambda "_" $ right (rustRtType @@ string "BigInt" @@ list ([] :: [TypedTerm R.Type])),
                _IntegerType_int8>>: lambda "_" $ right (rustPath @@ string "i8"),
                _IntegerType_int16>>: lambda "_" $ right (rustPath @@ string "i16"),
                _IntegerType_int32>>: lambda "_" $ right (rustPath @@ string "i32"),
                _IntegerType_int64>>: lambda "_" $ right (rustPath @@ string "i64"),
                _IntegerType_uint8>>: lambda "_" $ right (rustPath @@ string "u8"),
                _IntegerType_uint16>>: lambda "_" $ right (rustPath @@ string "u16"),
                _IntegerType_uint32>>: lambda "_" $ right (rustPath @@ string "u32"),
                _IntegerType_uint64>>: lambda "_" $ right (rustPath @@ string "u64")],
        _LiteralType_string>>:
          lambda "_" $ right (rustRtType @@ string "Str" @@ list ([] :: [TypedTerm R.Type]))]

-- =============================================================================
-- Literal value encoding
-- =============================================================================

-- | Encode a Hydra record field as a Rust struct field
encodeStructField :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Name -> FieldType -> Either Error R.StructField)
encodeStructField = def "encodeStructField" $
  doc "Encode a Hydra record field as a Rust struct field" $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "tname" $ lambda "ft" $
    "fname" <~ (project _FieldType _FieldType_name @@ var "ft") $
    Eithers.map
      (lambda "sftyp" $
         record R._StructField
           [
             R._StructField_name>>: rustFieldName @@ (unwrap _Name @@ var "fname"),
             R._StructField_type>>: var "sftyp",
             R._StructField_public>>: boolean True,
             R._StructField_doc>>: nothing])
      (encodeFieldType
         @@ var "cx"
         @@ var "g"
         @@ var "boxed"
         @@ var "tname"
         @@ var "fname"
         @@ (project _FieldType _FieldType_type @@ var "ft"))

-- =============================================================================
-- Enum variant encoding
-- =============================================================================

-- | Encode a Hydra term as a Rust expression for an owned value
encodeTerm :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Term -> Either Error R.Expression)
encodeTerm = def "encodeTerm" $
  doc "Encode a Hydra term as a Rust expression for an owned value" $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "term" $
    "targs" <~ (typeArguments @@ var "term") $
    "encodeAll" <~ ((primitive (Name "hydra.core.lib.eithers.mapList"))
         @@ (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed")) $
    "rtCall" <~ (lambda "name" $ lambda "sargs" $
         Eithers.map
           (lambda "stargs" $ rustCall @@ (rustRtPath @@ var "name" @@ var "stargs") @@ var "sargs")
           (Eithers.mapList (encodeType @@ var "cx" @@ var "g") (var "targs"))) $
    "array" <~ (lambda "es" $
         list
           [inject R._Expression R._Expression_array (inject R._ArrayExpr R._ArrayExpr_elements (var "es"))]) $
    "eta" <~ (lambda "domain" $
         encodeLambda
           @@ var "cx"
           @@ var "g"
           @@ var "boxed"
           @@ (record _Lambda
                 [
                   _Lambda_parameter>>: wrap _Name (string "v"),
                   _Lambda_domain>>: var "domain",
                   _Lambda_body>>:
                     applyTerm @@ var "term" @@ list [inject _Term _Term_variable (wrap _Name (string "v"))]])) $
    "copyPlace" <~ (lambda "isBoxed" $
         Eithers.map
           (lambda "place" $
              Logic.ifElse (var "isBoxed") (rustUnbox @@ var "place") (rustClone @@ var "place"))
           (encodePlace @@ var "cx" @@ var "g" @@ var "boxed" @@ var "term")) $
    match _Term
      (Strip.deannotateAndDetypeTerm @@ var "term")
      (Just (left (inject _Error _Error_other (wrap _OtherError (string "unexpected term variant")))))
      [
        _Term_application>>:
          lambda "_" $
            "spine" <~ (applicationSpine @@ var "term") $
            "onTerm" <~ (encodeApplication
                 @@ var "cx"
                 @@ var "g"
                 @@ var "boxed"
                 @@ (Pairs.first (var "spine"))
                 @@ (Pairs.second (var "spine"))) $
            Logic.ifElse
              (Equality.equal (Lists.length (Pairs.second (var "spine"))) (int32 1))
              (match _Term
                 (Strip.deannotateAndDetypeTerm @@ (Pairs.first (var "spine")))
                 (Just (var "onTerm"))
                 [
                   _Term_project>>:
                     lambda "proj" $
                       var "copyPlace"
                         @@ (Sets.member
                               (fieldKey
                                  @@ (project _Projection _Projection_typeName @@ var "proj")
                                  @@ (project _Projection _Projection_fieldName @@ var "proj"))
                               (var "boxed")),
                   _Term_unwrap>>:
                     lambda "tname" $
                       var "copyPlace"
                         @@ (Sets.member (fieldKey @@ var "tname" @@ asTerm wrappedField) (var "boxed"))])
              (var "onTerm"),
        _Term_either>>:
          lambda "e" $
            "side" <~ (lambda "name" $ lambda "body" $
                 Eithers.bind
                   (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed" @@ var "body")
                   (lambda "sbody" $
                      Eithers.map
                        (lambda "stargs" $
                           rustCall
                             @@ (inject R._Expression R._Expression_path
                                   (record R._ExprPath
                                      [
                                        R._ExprPath_global>>: boolean False,
                                        R._ExprPath_segments>>:
                                          list
                                            [
                                              rustSegment
                                                @@ string "hydra_rt"
                                                @@ list ([] :: [TypedTerm R.Type]),
                                              rustSegment @@ string "Either" @@ var "stargs",
                                              rustSegment @@ var "name" @@ list ([] :: [TypedTerm R.Type])]]))
                             @@ list [var "sbody"])
                        (Eithers.mapList (encodeType @@ var "cx" @@ var "g") (var "targs")))) $
            Eithers.either (var "side" @@ string "Left") (var "side" @@ string "Right") (var "e"),
        _Term_lambda>>: lambda "lam" $ encodeLambda @@ var "cx" @@ var "g" @@ var "boxed" @@ var "lam",
        _Term_project>>:
          lambda "proj" $
            var "eta"
              @@ (eliminatorDomain
                    @@ var "g"
                    @@ (project _Projection _Projection_typeName @@ var "proj")
                    @@ var "targs"),
        _Term_cases>>:
          lambda "cs" $
            var "eta"
              @@ (eliminatorDomain
                    @@ var "g"
                    @@ (project _CaseStatement _CaseStatement_typeName @@ var "cs")
                    @@ var "targs"),
        _Term_unwrap>>:
          lambda "tname" $ var "eta" @@ (eliminatorDomain @@ var "g" @@ var "tname" @@ var "targs"),
        _Term_let>>: lambda "lt" $ encodeLet @@ var "cx" @@ var "g" @@ var "boxed" @@ var "lt",
        _Term_list>>:
          lambda "els" $
            Eithers.bind
              (var "encodeAll" @@ var "els")
              (lambda "es" $ var "rtCall" @@ string "list" @@ (var "array" @@ var "es")),
        _Term_literal>>: lambda "lit" $ encodeLiteral @@ var "lit",
        _Term_map>>:
          lambda "m" $
            Eithers.bind
              (Eithers.mapList
                 (lambda "entry" $
                    Eithers.map
                      (lambda "es" $ inject R._Expression R._Expression_tuple (var "es"))
                      (var "encodeAll" @@ list [Pairs.first (var "entry"), Pairs.second (var "entry")]))
                 (Maps.toList (var "m")))
              (lambda "es" $ var "rtCall" @@ string "map" @@ (var "array" @@ var "es")),
        _Term_optional>>:
          lambda "mt" $
            Optionals.match
              (var "mt")
              (Eithers.map
                 (lambda "stargs" $
                    rustExprPathWith @@ list ([] :: [TypedTerm String]) @@ string "None" @@ var "stargs")
                 (Eithers.mapList (encodeType @@ var "cx" @@ var "g") (var "targs")))
              (lambda "val" $
                 Eithers.map
                   (lambda "sval" $ rustCall @@ (rustExprPath @@ string "Some") @@ list [var "sval"])
                   (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed" @@ var "val")),
        _Term_pair>>:
          lambda "p" $
            Eithers.map
              (lambda "es" $ inject R._Expression R._Expression_tuple (var "es"))
              (var "encodeAll" @@ list [Pairs.first (var "p"), Pairs.second (var "p")]),
        _Term_record>>:
          lambda "rec" $
            "rname" <~ (project _Record _Record_typeName @@ var "rec") $
            Eithers.map
              (lambda "sfields" $
                 inject R._Expression R._Expression_struct
                   (record R._StructExpr
                      [
                        R._StructExpr_path>>:
                          record R._ExprPath
                            [
                              R._ExprPath_global>>: boolean False,
                              R._ExprPath_segments>>:
                                Lists.concat2
                                  (Lists.map
                                     (lambda "s" $ rustSegment @@ var "s" @@ list ([] :: [TypedTerm R.Type]))
                                     (rustModulePath @@ var "rname"))
                                  (list
                                     [
                                       rustSegment
                                         @@ (rustTypeName @@ var "rname")
                                         @@ list ([] :: [TypedTerm R.Type])])],
                        R._StructExpr_fields>>:
                          Lists.concat2
                            (var "sfields")
                            (Lists.map
                               (lambda "e" $
                                  record R._FieldValue
                                    [
                                      R._FieldValue_name>>: string "phantom_",
                                      R._FieldValue_value>>: just (var "e")])
                               (rustPhantoms @@ var "g" @@ var "rname")),
                        R._StructExpr_rest>>: nothing]))
              (Eithers.mapList
                 (lambda "f" $
                    Eithers.map
                      (lambda "fval" $
                         record R._FieldValue
                           [
                             R._FieldValue_name>>:
                               rustFieldName @@ (unwrap _Name @@ (project _Field _Field_name @@ var "f")),
                             R._FieldValue_value>>:
                               just
                                 (rustStore
                                    @@ var "boxed"
                                    @@ var "rname"
                                    @@ (project _Field _Field_name @@ var "f")
                                    @@ var "fval")])
                      (encodeTerm
                         @@ var "cx"
                         @@ var "g"
                         @@ var "boxed"
                         @@ (project _Field _Field_term @@ var "f")))
                 (project _Record _Record_fields @@ var "rec")),
        _Term_set>>:
          lambda "s" $
            Eithers.bind
              (var "encodeAll" @@ (Sets.toList (var "s")))
              (lambda "es" $ var "rtCall" @@ string "set" @@ (var "array" @@ var "es")),
        _Term_inject>>:
          lambda "inj" $
            "tname" <~ (project _Injection _Injection_typeName @@ var "inj") $
            "fname" <~ (project _Field _Field_name @@ (project _Injection _Injection_field @@ var "inj")) $
            "variant" <~ (inject R._Expression R._Expression_path (rustVariantPath @@ var "tname" @@ var "fname")) $
            Eithers.bind
              (requireVariantType @@ var "g" @@ var "tname" @@ var "fname")
              (lambda "vtyp" $
                 Logic.ifElse
                   (isUnitVariantType @@ var "vtyp")
                   (right (var "variant"))
                   (Eithers.map
                      (lambda "sval" $
                         rustCall
                           @@ var "variant"
                           @@ (list [rustStore @@ var "boxed" @@ var "tname" @@ var "fname" @@ var "sval"]))
                      (encodeTerm
                         @@ var "cx"
                         @@ var "g"
                         @@ var "boxed"
                         @@ (project _Field _Field_term @@ (project _Injection _Injection_field @@ var "inj"))))),
        _Term_unit>>:
          lambda "_" $ right (inject R._Expression R._Expression_tuple (list ([] :: [TypedTerm ()]))),
        _Term_variable>>:
          lambda "name" $
            Optionals.match
              (globalTypeScheme @@ var "g" @@ var "name")
              (Logic.ifElse
                 (isLocalName @@ var "name")
                 (var "copyPlace" @@ boolean False)
                 (left
                    (inject _Error _Error_other
                       (wrap _OtherError
                          (Strings.concat2 (string "unknown definition: ") (unwrap _Name @@ var "name"))))))
              (lambda "ts" $
                 encodeReference
                   @@ var "cx"
                   @@ var "g"
                   @@ var "boxed"
                   @@ var "name"
                   @@ var "ts"
                   @@ var "targs"
                   @@ list ([] :: [TypedTerm Term])),
        _Term_wrap>>:
          lambda "wt" $
            "tname" <~ (project _WrappedTerm _WrappedTerm_typeName @@ var "wt") $
            Eithers.map
              (lambda "sbody" $
                 rustCall
                   @@ (rustConstructorPath @@ var "tname")
                   @@ (Lists.cons
                         (rustStore @@ var "boxed" @@ var "tname" @@ asTerm wrappedField @@ var "sbody")
                         (rustPhantoms @@ var "g" @@ var "tname")))
              (encodeTerm
                 @@ var "cx"
                 @@ var "g"
                 @@ var "boxed"
                 @@ (project _WrappedTerm _WrappedTerm_body @@ var "wt"))]

-- =============================================================================
-- Elimination encoding
-- =============================================================================

-- | Encode a Hydra term definition as a Rust function item. The signature gives the type parameters and the number of parameters.
encodeTermDefinition :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> TermDefinition -> Either Error R.ItemWithComments)
encodeTermDefinition = def "encodeTermDefinition" $
  doc "Encode a Hydra term definition as a Rust function item. The signature gives the type parameters and the number of parameters." $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "tdef" $
    "name" <~ (project _TermDefinition _TermDefinition_name @@ var "tdef") $
    Optionals.match
      (project _TermDefinition _TermDefinition_signature @@ var "tdef")
      (left
         (inject _Error _Error_other
            (wrap _OtherError
               (Strings.concat2 (string "term definition without a signature: ") (unwrap _Name @@ var "name")))))
      (lambda "sig" $
         "ts" <~ (Scoping.termSignatureToTypeScheme @@ var "sig") $
         "parts" <~ (functionParts
              @@ Sets.empty
              @@ (project _TypeScheme _TypeScheme_body @@ var "ts")
              @@ (project _TermDefinition _TermDefinition_body @@ var "tdef")) $
         "params" <~ (Pairs.first (var "parts")) $
         "result" <~ (Pairs.first (Pairs.second (var "parts"))) $
         "body" <~ (Pairs.second (Pairs.second (var "parts"))) $
         "g2" <~ (Lists.foldl
              (lambda "acc" $ lambda "p" $
                 Scoping.extendGraphForLambda
                   @@ var "acc"
                   @@ (record _Lambda
                         [
                           _Lambda_parameter>>: Pairs.first (var "p"),
                           _Lambda_domain>>: just (Pairs.second (var "p")),
                           _Lambda_body>>: var "body"]))
              (var "g")
              (var "params")) $
         Eithers.bind
           (Eithers.mapList
              (lambda "p" $
                 Eithers.map
                   (lambda "styp" $
                      record R._FnParam
                        [
                          R._FnParam_pattern>>: rustIdentPattern @@ (rustLocalName @@ (Pairs.first (var "p"))),
                          R._FnParam_type>>: var "styp"])
                   (encodeType @@ var "cx" @@ var "g" @@ (Pairs.second (var "p"))))
              (var "params"))
           (lambda "sparams" $
              Eithers.bind
                (encodeType @@ var "cx" @@ var "g" @@ var "result")
                (lambda "sresult" $
                   Eithers.map
                     (lambda "sbody" $
                        record R._ItemWithComments
                          [
                            R._ItemWithComments_doc>>: nothing,
                            R._ItemWithComments_visibility>>: injectUnit R._Visibility R._Visibility_public,
                            R._ItemWithComments_item>>:
                              inject R._Item R._Item_fn
                                (record R._FnDef
                                   [
                                     R._FnDef_name>>: rustFieldName @@ (Names.localNameOf @@ var "name"),
                                     R._FnDef_generics>>:
                                       Lists.map
                                         (rustTypeParameter
                                            @@ (project _TypeScheme _TypeScheme_constraints @@ var "ts"))
                                         (project _TypeScheme _TypeScheme_variables @@ var "ts"),
                                     R._FnDef_whereClause>>: nothing,
                                     R._FnDef_params>>: var "sparams",
                                     R._FnDef_returnType>>: just (var "sresult"),
                                     R._FnDef_body>>:
                                       record R._Block
                                         [
                                           R._Block_statements>>: list ([] :: [TypedTerm R.Statement]),
                                           R._Block_expression>>: just (var "sbody")],
                                     R._FnDef_public>>: boolean True,
                                     R._FnDef_async>>: boolean False,
                                     R._FnDef_const>>: boolean False,
                                     R._FnDef_unsafe>>: boolean False,
                                     R._FnDef_doc>>: nothing])])
                     (encodeTerm @@ var "cx" @@ var "g2" @@ var "boxed" @@ var "body"))))

-- =============================================================================
-- Module entry point
-- =============================================================================

-- | Encode a Hydra type as a Rust syntax type
encodeType :: TypedTermDefinition (InferenceContext -> Graph -> Type -> Either Error R.Type)
encodeType = def "encodeType" $
  doc "Encode a Hydra type as a Rust syntax type" $
  lambda "cx" $ lambda "g" $ lambda "t" $
    "typ" <~ (Strip.deannotateType @@ var "t") $
    match _Type
      (var "typ")
      Nothing
      [
        _Type_annotated>>:
          lambda "at" $
            encodeType @@ var "cx" @@ var "g" @@ (project _AnnotatedType _AnnotatedType_body @@ var "at"),
        _Type_application>>:
          lambda "at" $
            "spine" <~ (splitTypeApplication @@ var "typ" @@ list ([] :: [TypedTerm Type])) $
            match _Type
              (Pairs.first (var "spine"))
              (Just
                 (left (inject _Error _Error_other (wrap _OtherError (string "unsupported type application")))))
              [
                _Type_variable>>:
                  lambda "name" $
                    encodeTypeReference @@ var "cx" @@ var "g" @@ var "name" @@ (Pairs.second (var "spine"))],
        _Type_effect>>:
          lambda "inner" $
            Eithers.map
              (lambda "enc" $ rustRtType @@ string "Effect" @@ list [var "enc"])
              (encodeType @@ var "cx" @@ var "g" @@ var "inner"),
        _Type_unit>>: lambda "_" $ right (asTerm rustUnit),
        _Type_void>>: lambda "_" $ right (asTerm rustUnit),
        _Type_literal>>: lambda "lt" $ encodeLiteralType @@ var "lt",
        _Type_list>>:
          lambda "inner" $
            Eithers.map
              (lambda "enc" $ rustRtType @@ string "List" @@ list [var "enc"])
              (encodeType @@ var "cx" @@ var "g" @@ var "inner"),
        _Type_set>>:
          lambda "inner" $
            Eithers.map
              (lambda "enc" $ rustRtType @@ string "Set" @@ list [var "enc"])
              (encodeType @@ var "cx" @@ var "g" @@ var "inner"),
        _Type_map>>:
          lambda "mt" $
            Eithers.bind
              (encodeType @@ var "cx" @@ var "g" @@ (project _MapType _MapType_keys @@ var "mt"))
              (lambda "kt" $
                 Eithers.bind
                   (encodeType @@ var "cx" @@ var "g" @@ (project _MapType _MapType_values @@ var "mt"))
                   (lambda "vt" $ right (rustRtType @@ string "Map" @@ list [var "kt", var "vt"]))),
        _Type_optional>>:
          lambda "inner" $
            Eithers.map
              (lambda "enc" $ rustApply1 @@ string "Option" @@ var "enc")
              (encodeType @@ var "cx" @@ var "g" @@ var "inner"),
        _Type_either>>:
          lambda "et" $
            Eithers.bind
              (encodeType @@ var "cx" @@ var "g" @@ (project _EitherType _EitherType_left @@ var "et"))
              (lambda "lt" $
                 Eithers.bind
                   (encodeType @@ var "cx" @@ var "g" @@ (project _EitherType _EitherType_right @@ var "et"))
                   (lambda "rt" $ right (rustRtType @@ string "Either" @@ list [var "lt", var "rt"]))),
        _Type_pair>>:
          lambda "pt" $
            Eithers.bind
              (encodeType @@ var "cx" @@ var "g" @@ (project _PairType _PairType_first @@ var "pt"))
              (lambda "ft" $
                 Eithers.bind
                   (encodeType @@ var "cx" @@ var "g" @@ (project _PairType _PairType_second @@ var "pt"))
                   (lambda "st" $ right (inject R._Type R._Type_tuple (list [var "ft", var "st"])))),
        _Type_function>>:
          lambda "ft" $
            Eithers.bind
              (encodeType @@ var "cx" @@ var "g" @@ (project _FunctionType _FunctionType_domain @@ var "ft"))
              (lambda "dom" $
                 Eithers.bind
                   (encodeType
                      @@ var "cx"
                      @@ var "g"
                      @@ (project _FunctionType _FunctionType_codomain @@ var "ft"))
                   (lambda "cod" $ right (rustRtType @@ string "Fun" @@ list [var "dom", var "cod"]))),
        _Type_record>>:
          lambda "_" $
            left (inject _Error _Error_other (wrap _OtherError (string "unexpected anonymous record type"))),
        _Type_union>>:
          lambda "_" $
            left (inject _Error _Error_other (wrap _OtherError (string "unexpected anonymous union type"))),
        _Type_wrap>>:
          lambda "_" $
            left (inject _Error _Error_other (wrap _OtherError (string "unexpected anonymous wrap type"))),
        _Type_variable>>:
          lambda "name" $
            encodeTypeReference @@ var "cx" @@ var "g" @@ var "name" @@ list ([] :: [TypedTerm Type]),
        _Type_forall>>:
          lambda "fa" $
            encodeType @@ var "cx" @@ var "g" @@ (project _ForallType _ForallType_body @@ var "fa")]

-- =============================================================================
-- Term encoding
-- =============================================================================

-- | Encode a reference to a named type, with its type arguments
encodeTypeReference :: TypedTermDefinition (InferenceContext -> Graph -> Name -> [Type] -> Either Error R.Type)
encodeTypeReference = def "encodeTypeReference" $
  doc "Encode a reference to a named type, with its type arguments" $
  lambda "cx" $ lambda "g" $ lambda "name" $ lambda "args" $
    Eithers.map
      (lambda "sargs" $ rustTypePath @@ var "name" @@ var "sargs")
      (Eithers.mapList (encodeType @@ var "cx" @@ var "g") (var "args"))

-- | Encode a Hydra type definition as a Rust item
encodeTypeDefinition :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> TypeDefinition -> Either Error R.ItemWithComments)
encodeTypeDefinition = def "encodeTypeDefinition" $
  doc "Encode a Hydra type definition as a Rust item" $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "tdef" $
    "name" <~ (project _TypeDefinition _TypeDefinition_name @@ var "tdef") $
    "typ" <~ (project _TypeScheme _TypeScheme_body @@ (project _TypeDefinition _TypeDefinition_body @@ var "tdef")) $
    "lname" <~ (rustTypeName @@ var "name") $
    "split" <~ (splitForalls @@ var "typ") $
    "params" <~ (Lists.concat2
         (project _TypeScheme _TypeScheme_variables
            @@ (project _TypeDefinition _TypeDefinition_body @@ var "tdef"))
         (Pairs.first (var "split"))) $
    "dtyp" <~ (Pairs.second (var "split")) $
    "generics" <~ (Lists.map (rustTypeParameter @@ Maps.empty) (var "params")) $
    "aliasGenerics" <~ (Lists.map
         (lambda "v" $
            record R._GenericParam
              [
                R._GenericParam_name>>: Formatting.capitalize @@ (unwrap _Name @@ var "v"),
                R._GenericParam_bounds>>: list ([] :: [TypedTerm R.TypeParamBound])])
         (var "params")) $
    "unused" <~ (phantomParameters @@ (project _TypeDefinition _TypeDefinition_body @@ var "tdef")) $
    "phantoms" <~ (Logic.ifElse
         (Lists.isEmpty (var "unused"))
         (list ([] :: [TypedTerm R.Type]))
         (list [phantomType @@ var "unused"])) $
    "alias" <~ (lambda "styp" $
         inject R._Item R._Item_typeAlias
           (record R._TypeAlias
              [
                R._TypeAlias_name>>: var "lname",
                R._TypeAlias_generics>>: var "aliasGenerics",
                R._TypeAlias_type>>: var "styp",
                R._TypeAlias_public>>: boolean True,
                R._TypeAlias_doc>>: nothing])) $
    Eithers.bind
      (Logic.ifElse
         (Sets.member (var "name") (asTerm runtimeTypes))
         (right (var "alias" @@ (rustRtType @@ var "lname" @@ list ([] :: [TypedTerm R.Type]))))
         (match _Type
            (var "dtyp")
            (Just (Eithers.map (var "alias") (encodeType @@ var "cx" @@ var "g" @@ var "dtyp")))
            [
              _Type_record>>:
                lambda "rt" $
                  Eithers.bind
                    (Eithers.mapList
                       (encodeStructField @@ var "cx" @@ var "g" @@ var "boxed" @@ var "name")
                       (var "rt"))
                    (lambda "sfields" $
                       right
                         (inject R._Item R._Item_struct
                            (record R._StructDef
                               [
                                 R._StructDef_name>>: var "lname",
                                 R._StructDef_generics>>: var "generics",
                                 R._StructDef_whereClause>>: nothing,
                                 R._StructDef_body>>:
                                   inject R._StructBody R._StructBody_named
                                     (Lists.concat2
                                        (var "sfields")
                                        (Lists.map
                                           (lambda "p" $
                                              record R._StructField
                                                [
                                                  R._StructField_name>>: string "phantom_",
                                                  R._StructField_type>>: var "p",
                                                  R._StructField_public>>: boolean True,
                                                  R._StructField_doc>>: nothing])
                                           (var "phantoms"))),
                                 R._StructDef_derives>>: asTerm standardDerives,
                                 R._StructDef_public>>: boolean True,
                                 R._StructDef_doc>>: nothing]))),
              _Type_union>>:
                lambda "rt" $
                  Eithers.bind
                    (Eithers.mapList
                       (encodeEnumVariant @@ var "cx" @@ var "g" @@ var "boxed" @@ var "name")
                       (var "rt"))
                    (lambda "variants" $
                       right
                         (inject R._Item R._Item_enum
                            (record R._EnumDef
                               [
                                 R._EnumDef_name>>: var "lname",
                                 R._EnumDef_generics>>: var "generics",
                                 R._EnumDef_whereClause>>: nothing,
                                 R._EnumDef_variants>>:
                                   Lists.concat2
                                     (var "variants")
                                     (Lists.map
                                        (lambda "p" $
                                           record R._EnumVariant
                                             [
                                               R._EnumVariant_name>>: string "Phantom_",
                                               R._EnumVariant_body>>:
                                                 inject R._EnumVariantBody R._EnumVariantBody_tuple
                                                   (list
                                                      [
                                                        rustGenericType
                                                          @@ list [string "std", string "convert"]
                                                          @@ string "Infallible"
                                                          @@ list ([] :: [TypedTerm R.Type]),
                                                        var "p"]),
                                               R._EnumVariant_doc>>: nothing])
                                        (var "phantoms")),
                                 R._EnumDef_derives>>: asTerm standardDerives,
                                 R._EnumDef_public>>: boolean True,
                                 R._EnumDef_doc>>: nothing]))),
              _Type_wrap>>:
                lambda "wt" $
                  Eithers.bind
                    (encodeFieldType
                       @@ var "cx"
                       @@ var "g"
                       @@ var "boxed"
                       @@ var "name"
                       @@ asTerm wrappedField
                       @@ var "wt")
                    (lambda "styp" $
                       right
                         (inject R._Item R._Item_struct
                            (record R._StructDef
                               [
                                 R._StructDef_name>>: var "lname",
                                 R._StructDef_generics>>: var "generics",
                                 R._StructDef_whereClause>>: nothing,
                                 R._StructDef_body>>:
                                   inject R._StructBody R._StructBody_tuple
                                     (Lists.map
                                        (lambda "f" $
                                           record R._TupleField
                                             [
                                               R._TupleField_type>>: var "f",
                                               R._TupleField_public>>: boolean True])
                                        (Lists.cons (var "styp") (var "phantoms"))),
                                 R._StructDef_derives>>: asTerm standardDerives,
                                 R._StructDef_public>>: boolean True,
                                 R._StructDef_doc>>: nothing])))]))
      (lambda "item" $
         right
           (record R._ItemWithComments
              [
                R._ItemWithComments_doc>>: nothing,
                R._ItemWithComments_visibility>>: injectUnit R._Visibility R._Visibility_private,
                R._ItemWithComments_item>>: var "item"]))

-- =============================================================================
-- Term definition encoding
-- =============================================================================

-- =============================================================================
-- Struct field encoding
-- =============================================================================

-- | Convert a Hydra module to a map of file paths to Rust source code strings
moduleToRust :: TypedTermDefinition (Module -> [Definition] -> InferenceContext -> Graph -> Either Error (M.Map FilePath String))
moduleToRust = def "moduleToRust" $
  doc "Convert a Hydra module to a map of file paths to Rust source code strings" $
  lambda "mod" $ lambda "defs" $ lambda "cx" $ lambda "g" $
    "partitioned" <~ (Environment.partitionDefinitions @@ var "defs") $
    "typeDefs" <~ (Pairs.first (var "partitioned")) $
    "emptyG" <~ (record _Graph
         [
           _Graph_boundTerms>>: Maps.empty,
           _Graph_boundTypes>>: Maps.empty,
           _Graph_classConstraints>>: Maps.empty,
           _Graph_lambdaVariables>>: Sets.empty,
           _Graph_metadata>>: Maps.empty,
           _Graph_primitives>>: Maps.empty,
           _Graph_schemaTypes>>: project _Graph _Graph_schemaTypes @@ var "g",
           _Graph_typeVariables>>: Sets.empty]) $
    "termDefs" <~ (Lists.concat (Lists.map (hoistTermDefinition @@ var "emptyG") (Pairs.second (var "partitioned")))) $
    "g2" <~ (Scoping.extendGraphWithBindings
         @@ (Lists.map
               (lambda "td" $
                  record _Binding
                    [
                      _Binding_name>>: project _TermDefinition _TermDefinition_name @@ var "td",
                      _Binding_term>>: project _TermDefinition _TermDefinition_body @@ var "td",
                      _Binding_typeScheme>>:
                        Optionals.map
                          (asTerm Scoping.termSignatureToTypeScheme)
                          (project _TermDefinition _TermDefinition_signature @@ var "td")])
               (var "termDefs"))
         @@ var "g") $
    "boxed" <~ (boxedFields
         @@ (Maps.map
               (project _TypeScheme _TypeScheme_body)
               (Maps.union
                  (Maps.fromList
                     (Lists.map
                        (lambda "td" $
                           pair
                             (project _TypeDefinition _TypeDefinition_name @@ var "td")
                             (project _TypeDefinition _TypeDefinition_body @@ var "td"))
                        (var "typeDefs")))
                  (project _Graph _Graph_schemaTypes @@ var "g")))) $
    Eithers.bind
      (Eithers.mapList (encodeTypeDefinition @@ var "cx" @@ var "g" @@ var "boxed") (var "typeDefs"))
      (lambda "typeItems" $
         Eithers.bind
           (Eithers.mapList (encodeTermDefinition @@ var "cx" @@ var "g2" @@ var "boxed") (var "termDefs"))
           (lambda "termItems" $
              "allItems" <~ (Lists.concat2 (var "typeItems") (var "termItems")) $
              "crate" <~ (record R._Crate [R._Crate_items>>: var "allItems"]) $
              "code" <~ (SerializationSource.printExpr
                   @@ (SerializationSource.parenthesize @@ (RustSerdeSource.crateToExpr @@ var "crate"))) $
              "filePath" <~ (Names.moduleNameToFilePath
                   @@ (injectUnit _CaseConvention _CaseConvention_lowerSnake)
                   @@ (wrap _FileExtension (string "rs"))
                   @@ (project _Module _Module_name @@ var "mod")) $
              right (Maps.singleton (var "filePath") (var "code"))))

-- | Apply a type constructor to one type argument (e.g., Vec<T>)
rustApply1 :: TypedTermDefinition (String -> R.Type -> R.Type)
rustApply1 = def "rustApply1" $
  doc "Apply a type constructor to one type argument (e.g., Vec<T>)" $
  lambda "name" $ lambda "arg" $
    inject R._Type R._Type_path $
      record R._PathType [
        R._PathType_global>>: boolean False,
        R._PathType_segments>>: list [
          record R._PathSegment [
            R._PathSegment_name>>: var "name",
            R._PathSegment_arguments>>:
              inject R._GenericArguments R._GenericArguments_angleBracketed $
                record R._AngleBracketedArgs [
                  R._AngleBracketedArgs_args>>: list [
                    inject R._GenericArg R._GenericArg_type (var "arg")]]]]]

-- | A block expression. The statements of a block in final position join the enclosing one.
rustBlock :: TypedTermDefinition ([R.Statement] -> R.Expression -> R.Expression)
rustBlock = def "rustBlock" $
  doc "A block expression. The statements of a block in final position join the enclosing one." $
  lambda "stmts" $ lambda "expr" $
    "joined" <~ (match R._Expression
         (var "expr")
         (Just
            (record R._Block [R._Block_statements>>: var "stmts", R._Block_expression>>: just (var "expr")]))
         [
           R._Expression_block>>:
             lambda "b" $
               record R._Block
                 [
                   R._Block_statements>>:
                     Lists.concat2 (var "stmts") (project R._Block R._Block_statements @@ var "b"),
                   R._Block_expression>>: project R._Block R._Block_expression @@ var "b"]]) $
    Logic.ifElse
      (Lists.isEmpty (project R._Block R._Block_statements @@ var "joined"))
      (var "expr")
      (inject R._Expression R._Expression_block (var "joined"))

-- | Function call expression
rustCall :: TypedTermDefinition (R.Expression -> [R.Expression] -> R.Expression)
rustCall = def "rustCall" $
  doc "Function call expression" $
  lambda "fun" $ lambda "args" $
    inject R._Expression R._Expression_call $
      record R._CallExpr [
        R._CallExpr_function>>: var "fun",
        R._CallExpr_args>>: var "args"]

-- | Closure expression: |params| body
rustClosure :: TypedTermDefinition (Bool -> [R.ClosureParam] -> R.Expression -> R.Expression)
rustClosure = def "rustClosure" $
  doc "Closure expression: |params| body" $
  lambda "move" $ lambda "params" $ lambda "body" $
    inject R._Expression R._Expression_closure
      (record R._ClosureExpr
         [
           R._ClosureExpr_move>>: var "move",
           R._ClosureExpr_params>>: var "params",
           R._ClosureExpr_returnType>>: nothing,
           R._ClosureExpr_body>>: var "body"])

-- =============================================================================
-- Literal type encoding
-- =============================================================================

-- | Variable reference as a path expression
rustExprPath :: TypedTermDefinition (String -> R.Expression)
rustExprPath = def "rustExprPath" $
  doc "Variable reference as a path expression" $
  lambda "name" $
    inject R._Expression R._Expression_path $
      record R._ExprPath [
        R._ExprPath_global>>: boolean False,
        R._ExprPath_segments>>: list [
          record R._PathSegment [
            R._PathSegment_name>>: var "name",
            R._PathSegment_arguments>>: inject R._GenericArguments R._GenericArguments_none unit]]]

-- | The marker type for type parameters which occur nowhere in a definition
phantomType :: TypedTermDefinition ([Name] -> R.Type)
phantomType = def "phantomType" $
  doc "The marker type for type parameters which occur nowhere in a definition" $
  lambda "params" $
    "types" <~ (Lists.map (lambda "v" $ rustPath @@ (Formatting.capitalize @@ Core.unName (var "v"))) (var "params")) $
    rustGenericType @@ list [string "std", string "marker"] @@ string "PhantomData"
      @@ (Logic.ifElse (Equality.equal (Lists.length (var "types")) (int32 1))
        (var "types")
        (list [inject R._Type R._Type_tuple $ var "types"]))

-- | A path type, with generic arguments, if any, on the last segment
rustGenericType :: TypedTermDefinition ([String] -> String -> [R.Type] -> R.Type)
rustGenericType = def "rustGenericType" $
  doc "A path type, with generic arguments, if any, on the last segment" $
  lambda "prefix" $ lambda "name" $ lambda "args" $
    inject R._Type R._Type_path
      (record R._PathType
         [
           R._PathType_global>>: boolean False,
           R._PathType_segments>>:
             Lists.concat2
               (Lists.map
                  (lambda "s" $ rustSegment @@ var "s" @@ list ([] :: [TypedTerm R.Type]))
                  (var "prefix"))
               (list [rustSegment @@ var "name" @@ var "args"])])

-- | Construct a simple Rust path type (e.g., "String" -> String)
rustPath :: TypedTermDefinition (String -> R.Type)
rustPath = def "rustPath" $
  doc "Construct a simple Rust path type (e.g., \"String\" -> String)" $
  lambda "name" $
    inject R._Type R._Type_path $
      record R._PathType [
        R._PathType_global>>: boolean False,
        R._PathType_segments>>: list [
          record R._PathSegment [
            R._PathSegment_name>>: var "name",
            R._PathSegment_arguments>>: inject R._GenericArguments R._GenericArguments_none unit]]]

-- | The name of a field, as a Rust identifier
rustFieldName :: TypedTermDefinition (String -> String)
rustFieldName = def "rustFieldName" $
  doc "The name of a field, as a Rust identifier" $
  lambda "name" $ rustIdent @@ (Formatting.convertCaseCamelToLowerSnake @@ var "name")

-- | Make a name usable as a Rust identifier
rustIdent :: TypedTermDefinition (String -> String)
rustIdent = def "rustIdent" $
  doc "Make a name usable as a Rust identifier: keywords become raw identifiers, and the few which cannot be raw get an underscore" $
  lambda "name" $
    Logic.ifElse (Sets.member (var "name") (Sets.fromList (list (string <$> ["Self", "_", "crate", "self", "super"]))))
      (Strings.concat2 (var "name") (string "_"))
      (Logic.ifElse (Sets.member (var "name") (asTerm rustKeywords))
        (Strings.concat2 (string "r#") (var "name"))
        (var "name"))

-- | The strict and reserved keywords of Rust
rustKeywords :: TypedTermDefinition (S.Set String)
rustKeywords = def "rustKeywords" $
  doc "The strict and reserved keywords of Rust" $
  Sets.fromList $ list $ string <$> [
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do",
    "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop",
    "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "self", "static",
    "struct", "super", "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use", "virtual",
    "where", "while", "yield"]

-- | The name of a type, as a Rust identifier
rustTypeName :: TypedTermDefinition (Name -> String)
rustTypeName = def "rustTypeName" $
  doc "The name of a type, as a Rust identifier" $
  lambda "name" $ rustIdent @@ (Formatting.capitalize @@ (Names.localNameOf @@ var "name"))

-- | A reference to a type: a full path from the crate root for a qualified name, and otherwise a type parameter
rustTypePath :: TypedTermDefinition (Name -> [R.Type] -> R.Type)
rustTypePath = def "rustTypePath" $
  doc "A reference to a type: a full path from the crate root for a qualified name, and otherwise a type parameter" $
  lambda "name" $ lambda "args" $
    Logic.ifElse
      (isLocalName @@ var "name")
      (rustGenericType
         @@ list ([] :: [TypedTerm String])
         @@ (Formatting.capitalize @@ (unwrap _Name @@ var "name"))
         @@ var "args")
      (rustGenericType @@ (rustModulePath @@ var "name") @@ (rustTypeName @@ var "name") @@ var "args")

-- | A type from the hydra-rt runtime crate
rustRtType :: TypedTermDefinition (String -> [R.Type] -> R.Type)
rustRtType = def "rustRtType" $
  doc "A type from the hydra-rt runtime crate. Generated type definitions name only these, never Box, Vec, BTreeMap or BTreeSet." $
  lambda "name" $ lambda "args" $
    rustGenericType @@ list [string "hydra_rt"] @@ var "name" @@ var "args"

-- | The Rust unit type ()
rustUnit :: TypedTermDefinition R.Type
rustUnit = def "rustUnit" $
  doc "The Rust unit type ()" $
  inject R._Type R._Type_unit unit

-- =============================================================================
-- Rust expression AST helpers
-- =============================================================================

-- | The standard set of derive macros applied to generated structs and enums
standardDerives :: TypedTermDefinition [String]
standardDerives = def "standardDerives" $
  doc "The standard set of derive macros applied to generated structs and enums" $
  list $ string <$> ["Clone", "Debug", "PartialEq", "Eq", "PartialOrd", "Ord"]

-- =============================================================================
-- Rust type AST helpers
-- =============================================================================

-- | The function at the head of nested applications, and the arguments in order. Type arguments may occur at any depth, since hoisting puts captured variables before them; all are moved to the head.
applicationSpine :: TypedTermDefinition (Term -> (Term, [Term]))
applicationSpine = def "applicationSpine" $
  doc "The function at the head of nested applications, and the arguments in order. Type arguments may occur at any depth, since hoisting puts captured variables before them; all are moved to the head." $
  lambda "term" $
    "go" <~ (lambda "t" $ lambda "targs" $ lambda "args" $
         match _Term
           (Strip.deannotateTerm @@ var "t")
           (Just (pair (applyTypes @@ var "t" @@ var "targs") (var "args")))
           [
             _Term_application>>:
               lambda "app" $
                 var "go"
                   @@ (project _Application _Application_function @@ var "app")
                   @@ var "targs"
                   @@ (Lists.cons (project _Application _Application_argument @@ var "app") (var "args")),
             _Term_typeApplication>>:
               lambda "ta" $
                 var "go"
                   @@ (project _TypeApplicationTerm _TypeApplicationTerm_body @@ var "ta")
                   @@ (Lists.cons
                         (project _TypeApplicationTerm _TypeApplicationTerm_type @@ var "ta")
                         (var "targs"))
                   @@ var "args"]) $
    var "go" @@ var "term" @@ list ([] :: [TypedTerm Type]) @@ list ([] :: [TypedTerm Term])

-- | Apply a term to each of the given arguments in turn
applyTerm :: TypedTermDefinition (Term -> [Term] -> Term)
applyTerm = def "applyTerm" $
  doc "Apply a term to each of the given arguments in turn" $
  lambda "fun" $ lambda "args" $
    Lists.foldl
      (lambda "f" $ lambda "a" $
         inject _Term _Term_application
           (record _Application [_Application_function>>: var "f", _Application_argument>>: var "a"]))
      (var "fun")
      (var "args")

-- | Apply a term to each of the given type arguments in turn
applyTypes :: TypedTermDefinition (Term -> [Type] -> Term)
applyTypes = def "applyTypes" $
  doc "Apply a term to each of the given type arguments in turn" $
  lambda "term" $ lambda "targs" $
    Lists.foldl
      (lambda "t" $ lambda "a" $
         inject _Term _Term_typeApplication
           (record _TypeApplicationTerm
              [_TypeApplicationTerm_body>>: var "t", _TypeApplicationTerm_type>>: var "a"]))
      (var "term")
      (var "targs")

-- | The record fields, union variants and wrapped bodies which are stored behind a pointer, as keys made by 'fieldKey'. These are the ones which directly contain a member of the strongly connected component of their own type.
boxedFields :: TypedTermDefinition (M.Map Name Type -> S.Set Name)
boxedFields = def "boxedFields" $
  doc "The record fields, union variants and wrapped bodies which are stored behind a pointer, as keys made by 'fieldKey'. These are the ones which directly contain a member of the strongly connected component of their own type." $
  lambda "types" $
    "components" <~ (Sorting.topologicalSortComponents
         @@ (Lists.map
               (lambda "nt" $
                  pair
                    (Pairs.first (var "nt"))
                    (Sets.toList (Variables.freeVariablesInType @@ (Pairs.second (var "nt")))))
               (Maps.toList (var "types")))) $
    "componentOf" <~ (Maps.fromList
         (Lists.concat
            (Lists.map
               (lambda "comp" $
                  Lists.map (lambda "n" $ pair (var "n") (Sets.fromList (var "comp"))) (var "comp"))
               (var "components")))) $
    "boxedOf" <~ (lambda "nt" $
         "name" <~ (Pairs.first (var "nt")) $
         "own" <~ (Maps.findWithDefault Sets.empty (var "name") (var "componentOf")) $
         "check" <~ (lambda "owner" $ lambda "ft" $
              Logic.ifElse
                (Sets.isEmpty
                   (Sets.intersection
                      (var "own")
                      (directTypeNames @@ (project _FieldType _FieldType_type @@ var "ft"))))
                (list ([] :: [TypedTerm Name]))
                (list [fieldKey @@ var "owner" @@ (project _FieldType _FieldType_name @@ var "ft")])) $
         match _Type
           (Pairs.second (splitForalls @@ (Pairs.second (var "nt"))))
           (Just (list ([] :: [TypedTerm Name])))
           [
             _Type_record>>: lambda "rt" $ Lists.concat (Lists.map (var "check" @@ var "name") (var "rt")),
             _Type_union>>:
               lambda "rt" $
                 Lists.concat
                   (Lists.map
                      (lambda "ft" $
                         match _Type
                           (Strip.deannotateType @@ (project _FieldType _FieldType_type @@ var "ft"))
                           (Just (var "check" @@ var "name" @@ var "ft"))
                           [
                             _Type_record>>:
                               lambda "sfields" $
                                 Lists.concat
                                   (Lists.map
                                      (var "check"
                                         @@ (fieldKey
                                               @@ var "name"
                                               @@ (project _FieldType _FieldType_name @@ var "ft")))
                                      (var "sfields"))])
                      (var "rt")),
             _Type_wrap>>:
               lambda "wt" $
                 var "check"
                   @@ var "name"
                   @@ (record _FieldType [_FieldType_name>>: asTerm wrappedField, _FieldType_type>>: var "wt"])]) $
    Sets.fromList (Lists.concat (Lists.map (var "boxedOf") (Maps.toList (var "types"))))

-- | The type names which a value of a given type contains without an indirection. Lists, sets, maps and functions are already indirect.
directTypeNames :: TypedTermDefinition (Type -> S.Set Name)
directTypeNames = def "directTypeNames" $
  doc "The type names which a value of a given type contains without an indirection. Lists, sets, maps and functions are already indirect." $
  lambda "t" $
    match _Type
      (Strip.deannotateType @@ var "t")
      (Just Sets.empty)
      [
        _Type_application>>:
          lambda "at" $
            Sets.union
              (directTypeNames @@ (project _ApplicationType _ApplicationType_function @@ var "at"))
              (directTypeNames @@ (project _ApplicationType _ApplicationType_argument @@ var "at")),
        _Type_either>>:
          lambda "et" $
            Sets.union
              (directTypeNames @@ (project _EitherType _EitherType_left @@ var "et"))
              (directTypeNames @@ (project _EitherType _EitherType_right @@ var "et")),
        _Type_forall>>: lambda "fa" $ directTypeNames @@ (project _ForallType _ForallType_body @@ var "fa"),
        _Type_optional>>: lambda "inner" $ directTypeNames @@ var "inner",
        _Type_pair>>:
          lambda "pt" $
            Sets.union
              (directTypeNames @@ (project _PairType _PairType_first @@ var "pt"))
              (directTypeNames @@ (project _PairType _PairType_second @@ var "pt")),
        _Type_variable>>: lambda "name" $ Sets.singleton (var "name")]

-- | The type which a projection, case statement or unwrap applies to, given the name of the type and the type arguments of the term. None if the type arguments are not known.
eliminatorDomain :: TypedTermDefinition (Graph -> Name -> [Type] -> Maybe Type)
eliminatorDomain = def "eliminatorDomain" $
  doc "The type which a projection, case statement or unwrap applies to, given the name of the type and the type arguments of the term. None if the type arguments are not known." $
  lambda "g" $ lambda "tname" $ lambda "targs" $
    Optionals.bind
      (Maps.lookup (var "tname") (project _Graph _Graph_schemaTypes @@ var "g"))
      (lambda "ts" $
         Logic.ifElse
           (Equality.equal (Lists.length (var "targs")) (typeParameterCount @@ var "ts"))
           (just
              (Lists.foldl
                 (lambda "t" $ lambda "a" $
                    inject _Type _Type_application
                      (record _ApplicationType
                         [_ApplicationType_function>>: var "t", _ApplicationType_argument>>: var "a"]))
                 (inject _Type _Type_variable (var "tname"))
                 (var "targs")))
           nothing)

-- | Encode the application of a term to one or more arguments. Annotations and type-level forms around the function are ignored, except for its type arguments.
encodeApplication :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Term -> [Term] -> Either Error R.Expression)
encodeApplication = def "encodeApplication" $
  doc "Encode the application of a term to one or more arguments. Annotations and type-level forms around the function are ignored, except for its type arguments." $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "fun" $ lambda "args" $
    "head" <~ (Strip.deannotateAndDetypeTerm @@ var "fun") $
    "arg" <~ (Optionals.withDefault (injectUnit _Term _Term_unit) (Lists.head (var "args"))) $
    "rest" <~ (Lists.drop (int32 1) (var "args")) $
    "onHead" <~ (lambda "e" $ encodeCalls @@ var "cx" @@ var "g" @@ var "boxed" @@ var "e" @@ var "args") $
    "onRest" <~ (lambda "e" $ encodeCalls @@ var "cx" @@ var "g" @@ var "boxed" @@ var "e" @@ var "rest") $
    match _Term
      (var "head")
      (Just (Eithers.bind (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed" @@ var "head") (var "onHead")))
      [
        _Term_cases>>:
          lambda "cs" $
            Eithers.bind
              (encodeMatch @@ var "cx" @@ var "g" @@ var "boxed" @@ var "cs" @@ var "arg")
              (var "onRest"),
        _Term_lambda>>:
          lambda "lam" $
            Eithers.bind
              (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed" @@ var "arg")
              (lambda "sarg" $
                 Eithers.bind
                   (encodeTerm
                      @@ var "cx"
                      @@ (Scoping.extendGraphForLambda @@ var "g" @@ var "lam")
                      @@ var "boxed"
                      @@ (project _Lambda _Lambda_body @@ var "lam"))
                   (lambda "sbody" $
                      var "onRest"
                        @@ (rustBlock
                              @@ (list
                                    [
                                      rustLetStatement
                                        @@ (rustLocalName @@ (project _Lambda _Lambda_parameter @@ var "lam"))
                                        @@ nothing
                                        @@ var "sarg"])
                              @@ var "sbody"))),
        _Term_project>>:
          lambda "_" $
            Eithers.bind
              (encodeTerm
                 @@ var "cx"
                 @@ var "g"
                 @@ var "boxed"
                 @@ (applyTerm @@ var "head" @@ list [var "arg"]))
              (var "onRest"),
        _Term_unwrap>>:
          lambda "_" $
            Eithers.bind
              (encodeTerm
                 @@ var "cx"
                 @@ var "g"
                 @@ var "boxed"
                 @@ (applyTerm @@ var "head" @@ list [var "arg"]))
              (var "onRest"),
        _Term_variable>>:
          lambda "name" $
            Optionals.match
              (globalTypeScheme @@ var "g" @@ var "name")
              (Eithers.bind (encodePlace @@ var "cx" @@ var "g" @@ var "boxed" @@ var "head") (var "onHead"))
              (lambda "ts" $
                 encodeReference
                   @@ var "cx"
                   @@ var "g"
                   @@ var "boxed"
                   @@ var "name"
                   @@ var "ts"
                   @@ (typeArguments @@ var "fun")
                   @@ var "args")]

-- | Encode the arguments of a call. An argument in a lazy position is passed as a closure, so that the callee decides whether to evaluate it.
encodeArguments :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> [Bool] -> [Term] -> Either Error [R.Expression])
encodeArguments = def "encodeArguments" $
  doc "Encode the arguments of a call. An argument in a lazy position is passed as a closure, so that the callee decides whether to evaluate it." $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "lazy" $ lambda "args" $
    Eithers.mapList
      (lambda "p" $
         Eithers.map
           (lambda "sarg" $
              Logic.ifElse
                (Pairs.first (var "p"))
                (rustClosure @@ boolean False @@ list ([] :: [TypedTerm R.ClosureParam]) @@ var "sarg")
                (var "sarg"))
           (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed" @@ (Pairs.second (var "p"))))
      (Lists.zip (var "lazy") (var "args"))

-- | Call a stored function with each of the given arguments in turn
encodeCalls :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> R.Expression -> [Term] -> Either Error R.Expression)
encodeCalls = def "encodeCalls" $
  doc "Call a stored function with each of the given arguments in turn" $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "expr" $ lambda "args" $
    Eithers.map
      (lambda "sargs" $
         Lists.foldl
           (lambda "f" $ lambda "a" $ rustMethodCall @@ var "f" @@ string "call" @@ list [var "a"])
           (var "expr")
           (var "sargs"))
      (Eithers.mapList (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed") (var "args"))

-- | Encode the type of a record field, union variant or wrapped body. The pointer, if there is one, goes around the whole type, so that a field differs from a free-standing value of the same type only by the pointer.
encodeFieldType :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Name -> Name -> Type -> Either Error R.Type)
encodeFieldType = def "encodeFieldType" $
  doc "Encode the type of a record field, union variant or wrapped body. The pointer, if there is one, goes around the whole type, so that a field differs from a free-standing value of the same type only by the pointer." $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "tname" $ lambda "fname" $ lambda "ftyp" $
    Eithers.map
      (lambda "styp" $
         Logic.ifElse
           (Sets.member (fieldKey @@ var "tname" @@ var "fname") (var "boxed"))
           (rustRtType @@ string "P" @@ list [var "styp"])
           (var "styp"))
      (encodeType @@ var "cx" @@ var "g" @@ var "ftyp")

-- | Encode a lambda as a stored function
encodeLambda :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Lambda -> Either Error R.Expression)
encodeLambda = def "encodeLambda" $
  doc "Encode a lambda as a stored function" $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "lam" $
    Eithers.bind
      (Eithers.mapOptional (encodeType @@ var "cx" @@ var "g") (project _Lambda _Lambda_domain @@ var "lam"))
      (lambda "sdom" $
         Eithers.map
           (lambda "sbody" $
              rustCapture
                @@ (localNamesIn @@ (inject _Term _Term_lambda (var "lam")))
                @@ (rustCall
                      @@ (rustExprPathWith
                            @@ list [string "hydra_rt", string "Fun"]
                            @@ string "new"
                            @@ list ([] :: [TypedTerm R.Type]))
                      @@ (list
                            [
                              rustClosure
                                @@ boolean True
                                @@ (list
                                      [
                                        record R._ClosureParam
                                          [
                                            R._ClosureParam_pattern>>:
                                              rustIdentPattern
                                                @@ (rustLocalName
                                                      @@ (project _Lambda _Lambda_parameter @@ var "lam")),
                                            R._ClosureParam_type>>: var "sdom"]])
                                @@ var "sbody"])))
           (encodeTerm
              @@ var "cx"
              @@ (Scoping.extendGraphForLambda @@ var "g" @@ var "lam")
              @@ var "boxed"
              @@ (project _Lambda _Lambda_body @@ var "lam")))

-- | Encode a let term as a block. Bindings are emitted in dependency order, and those which take work are evaluated on first use: Hydra's let is lazy, and a binding may be meaningful only on some paths through the body.
encodeLet :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Let -> Either Error R.Expression)
encodeLet = def "encodeLet" $
  doc "Encode a let term as a block. Bindings are emitted in dependency order, and those which take work are evaluated on first use: Hydra's let is lazy, and a binding may be meaningful only on some paths through the body." $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "lt" $
    "isLazy" <~ (lambda "b" $ Logic.not (isCheapTerm @@ (project _Binding _Binding_term @@ var "b"))) $
    "g2" <~ (Scoping.extendGraphForLet
         @@ (lambda "_" $ lambda "b" $
               Logic.ifElse (var "isLazy" @@ var "b") (just (injectUnit _Term _Term_unit)) nothing)
         @@ var "g"
         @@ var "lt") $
    "encodeBinding" <~ (lambda "b" $
         Eithers.bind
           (encodeTerm @@ var "cx" @@ var "g2" @@ var "boxed" @@ (project _Binding _Binding_term @@ var "b"))
           (lambda "sterm" $
              Eithers.map
                (lambda "styp" $
                   Logic.ifElse
                     (var "isLazy" @@ var "b")
                     (rustLetStatement
                        @@ (rustLocalName @@ (project _Binding _Binding_name @@ var "b"))
                        @@ (Optionals.map
                              (lambda "t" $ rustRtType @@ string "Lazy" @@ list [var "t"])
                              (var "styp"))
                        @@ (rustCapture
                              @@ (localNamesIn @@ (project _Binding _Binding_term @@ var "b"))
                              @@ (rustCall
                                    @@ (rustExprPathWith
                                          @@ list [string "hydra_rt", string "Lazy"]
                                          @@ string "new"
                                          @@ list ([] :: [TypedTerm R.Type]))
                                    @@ (list
                                          [
                                            rustClosure
                                              @@ boolean True
                                              @@ list ([] :: [TypedTerm R.ClosureParam])
                                              @@ var "sterm"]))))
                     (rustLetStatement
                        @@ (rustLocalName @@ (project _Binding _Binding_name @@ var "b"))
                        @@ var "styp"
                        @@ var "sterm"))
                (Eithers.mapOptional
                   (lambda "ts" $
                      encodeType @@ var "cx" @@ var "g" @@ (project _TypeScheme _TypeScheme_body @@ var "ts"))
                   (project _Binding _Binding_typeScheme @@ var "b")))) $
    Eithers.bind
      (Eithers.bind
         (sortBindings @@ (project _Let _Let_bindings @@ var "lt"))
         ((primitive (Name "hydra.core.lib.eithers.mapList")) @@ var "encodeBinding"))
      (lambda "stmts" $
         Eithers.map
           (rustBlock @@ var "stmts")
           (encodeTerm @@ var "cx" @@ var "g2" @@ var "boxed" @@ (project _Let _Let_body @@ var "lt")))

-- | Encode a case statement which is applied to an argument
encodeMatch :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> CaseStatement -> Term -> Either Error R.Expression)
encodeMatch = def "encodeMatch" $
  doc "Encode a case statement which is applied to an argument" $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "cs" $ lambda "arg" $
    "tname" <~ (project _CaseStatement _CaseStatement_typeName @@ var "cs") $
    "encodeArm" <~ (lambda "alt" $
         "fname" <~ (project _CaseAlternative _CaseAlternative_name @@ var "alt") $
         "handler" <~ (project _CaseAlternative _CaseAlternative_handler @@ var "alt") $
         "path" <~ (rustVariantPath @@ var "tname" @@ var "fname") $
         Eithers.bind
           (requireVariantType @@ var "g" @@ var "tname" @@ var "fname")
           (lambda "vtyp" $
              "lam" <~ (match _Term
                   (Strip.deannotateAndDetypeTerm @@ var "handler")
                   (Just
                      ("v" <~ (Variables.freshNameAvoiding
                            @@ (wrap _Name (string "v"))
                            @@ (Variables.freeVariablesInTerm @@ var "handler")) $
                       record _Lambda
                         [
                           _Lambda_parameter>>: var "v",
                           _Lambda_domain>>: nothing,
                           _Lambda_body>>:
                             applyTerm @@ var "handler" @@ list [inject _Term _Term_variable (var "v")]]))
                   [_Term_lambda>>: lambda "lam" $ var "lam"]) $
              "param" <~ (rustLocalName @@ (project _Lambda _Lambda_parameter @@ var "lam")) $
              "used" <~ (Sets.member
                   (project _Lambda _Lambda_parameter @@ var "lam")
                   (Variables.freeVariablesInTerm @@ (project _Lambda _Lambda_body @@ var "lam"))) $
              "isUnit" <~ (isUnitVariantType @@ var "vtyp") $
              "isBoxed" <~ (Sets.member (fieldKey @@ var "tname" @@ var "fname") (var "boxed")) $
              "rebind" <~ (lambda "e" $ list [rustLetStatement @@ var "param" @@ nothing @@ var "e"]) $
              Eithers.map
                (lambda "sbody" $
                   record R._MatchArm
                     [
                       R._MatchArm_pattern>>:
                         Logic.ifElse
                           (var "isUnit")
                           (inject R._Pattern R._Pattern_path (var "path"))
                           (inject R._Pattern R._Pattern_tupleStruct
                              (record R._TupleStructPattern
                                 [
                                   R._TupleStructPattern_path>>: var "path",
                                   R._TupleStructPattern_elements>>:
                                     list
                                       [
                                         Logic.ifElse
                                           (var "used")
                                           (rustIdentPattern @@ var "param")
                                           (injectUnit R._Pattern R._Pattern_wildcard)]])),
                       R._MatchArm_guard>>: nothing,
                       R._MatchArm_body>>:
                         rustBlock
                           @@ (Logic.ifElse
                                 (var "used")
                                 (Logic.ifElse
                                    (var "isUnit")
                                    (var "rebind"
                                       @@ (inject R._Expression R._Expression_tuple
                                             (list ([] :: [TypedTerm ()]))))
                                    (Logic.ifElse
                                       (var "isBoxed")
                                       (var "rebind" @@ (rustUnbox @@ (rustExprPath @@ var "param")))
                                       (list ([] :: [TypedTerm R.Statement]))))
                                 (list ([] :: [TypedTerm R.Statement])))
                           @@ var "sbody"])
                (encodeTerm
                   @@ var "cx"
                   @@ (Scoping.extendGraphForLambda @@ var "g" @@ var "lam")
                   @@ var "boxed"
                   @@ (project _Lambda _Lambda_body @@ var "lam")))) $
    Eithers.bind
      (Eithers.mapList (var "encodeArm") (project _CaseStatement _CaseStatement_cases @@ var "cs"))
      (lambda "arms" $
         Eithers.bind
           (Eithers.mapOptional
              (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed")
              (project _CaseStatement _CaseStatement_default @@ var "cs"))
           (lambda "sdef" $
              Eithers.map
                (lambda "sarg" $
                   inject R._Expression R._Expression_match
                     (record R._MatchExpr
                        [
                          R._MatchExpr_scrutinee>>: rustOperand @@ var "sarg",
                          R._MatchExpr_arms>>:
                            Lists.concat2
                              (var "arms")
                              (Optionals.match
                                 (var "sdef")
                                 (Logic.ifElse
                                    (Ordering.lt
                                       (Lists.length (var "arms"))
                                       (Lists.length (unionFields @@ var "g" @@ var "tname")))
                                    (list [rustUnreachableArm @@ var "tname"])
                                    (list ([] :: [TypedTerm R.MatchArm])))
                                 (lambda "e" $
                                    list
                                      [
                                        record R._MatchArm
                                          [
                                            R._MatchArm_pattern>>: injectUnit R._Pattern R._Pattern_wildcard,
                                            R._MatchArm_guard>>: nothing,
                                            R._MatchArm_body>>: var "e"]]))]))
                (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed" @@ var "arg")))

-- | Encode a term as an expression which is only read, not consumed: a variable, or a field or wrapped body of another such expression. Any other term is encoded as a value.
encodePlace :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Term -> Either Error R.Expression)
encodePlace = def "encodePlace" $
  doc "Encode a term as an expression which is only read, not consumed: a variable, or a field or wrapped body of another such expression. Any other term is encoded as a value." $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "term" $
    "dterm" <~ (Strip.deannotateAndDetypeTerm @@ var "term") $
    "asValue" <~ (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed" @@ var "term") $
    match _Term
      (var "dterm")
      (Just (var "asValue"))
      [
        _Term_application>>:
          lambda "app" $
            "arg" <~ (project _Application _Application_argument @@ var "app") $
            match _Term
              (Strip.deannotateAndDetypeTerm @@ (project _Application _Application_function @@ var "app"))
              (Just (var "asValue"))
              [
                _Term_project>>:
                  lambda "proj" $
                    Eithers.map
                      (lambda "obj" $
                         inject R._Expression R._Expression_fieldAccess
                           (record R._FieldAccessExpr
                              [
                                R._FieldAccessExpr_object>>: var "obj",
                                R._FieldAccessExpr_field>>:
                                  rustFieldName
                                    @@ (unwrap _Name
                                          @@ (project _Projection _Projection_fieldName @@ var "proj"))]))
                      (encodePlace @@ var "cx" @@ var "g" @@ var "boxed" @@ var "arg"),
                _Term_unwrap>>:
                  lambda "_" $
                    Eithers.map
                      (lambda "obj" $
                         inject R._Expression R._Expression_tupleIndex
                           (record R._TupleIndexExpr
                              [R._TupleIndexExpr_tuple>>: var "obj", R._TupleIndexExpr_index>>: int32 0]))
                      (encodePlace @@ var "cx" @@ var "g" @@ var "boxed" @@ var "arg")],
        _Term_variable>>:
          lambda "name" $
            "local" <~ (rustExprPath @@ (rustLocalName @@ var "name")) $
            Logic.ifElse
              (isLocalName @@ var "name")
              (right
                 (Logic.ifElse
                    (Maps.member (var "name") (project _Graph _Graph_metadata @@ var "g"))
                    (rustMethodCall @@ var "local" @@ string "force" @@ list ([] :: [TypedTerm R.Expression]))
                    (var "local")))
              (var "asValue")]

-- | Encode a reference to a term definition or primitive, applied to zero or more arguments. Rust calls take all arguments at once, so a partial application becomes a lambda, and any further arguments go to the resulting function.
encodeReference :: TypedTermDefinition (InferenceContext -> Graph -> S.Set Name -> Name -> TypeScheme -> [Type] -> [Term] -> Either Error R.Expression)
encodeReference = def "encodeReference" $
  doc "Encode a reference to a term definition or primitive, applied to zero or more arguments. Rust calls take all arguments at once, so a partial application becomes a lambda, and any further arguments go to the resulting function." $
  lambda "cx" $ lambda "g" $ lambda "boxed" $ lambda "name" $ lambda "ts" $ lambda "targs" $ lambda "args" $
    "arity" <~ (Arity.typeSchemeArity @@ var "ts") $
    "known" <~ (Equality.equal
         (Lists.length (var "targs"))
         (Lists.length (project _TypeScheme _TypeScheme_variables @@ var "ts"))) $
    "taken" <~ (Lists.take (var "arity") (var "args")) $
    "onCallee" <~ (lambda "e" $
         encodeCalls
           @@ var "cx"
           @@ var "g"
           @@ var "boxed"
           @@ var "e"
           @@ (Lists.drop (var "arity") (var "args"))) $
    Logic.ifElse
      (Ordering.lt (Lists.length (var "args")) (var "arity"))
      (encodeTerm
         @@ var "cx"
         @@ var "g"
         @@ var "boxed"
         @@ (etaExpand @@ var "name" @@ var "ts" @@ var "targs" @@ var "args"))
      (Logic.ifElse
         (Equality.equal (unwrap _Name @@ var "name") (string "hydra.core.lib.logic.ifElse"))
         (Eithers.bind
            (Eithers.mapList (encodeTerm @@ var "cx" @@ var "g" @@ var "boxed") (var "taken"))
            (lambda "sargs" $
               Optionals.match
                 (rustIf @@ var "sargs")
                 (left (inject _Error _Error_other (wrap _OtherError (string "malformed conditional"))))
                 (var "onCallee")))
         (Eithers.bind
            (Eithers.mapList
               (encodeType @@ var "cx" @@ var "g")
               (Logic.ifElse (var "known") (var "targs") (list ([] :: [TypedTerm Type]))))
            (lambda "stargs" $
               Eithers.bind
                 (encodeArguments
                    @@ var "cx"
                    @@ var "g"
                    @@ var "boxed"
                    @@ (lazyParameters @@ var "g" @@ var "name" @@ var "arity")
                    @@ var "taken")
                 (lambda "sargs" $
                    var "onCallee"
                      @@ (rustCall @@ (rustTermPath @@ var "name" @@ var "stargs") @@ var "sargs")))))

-- | A partial application of a definition or primitive, as nested lambdas around a full one. Arguments which take work are bound first, so that they are evaluated once and not at each call.
etaExpand :: TypedTermDefinition (Name -> TypeScheme -> [Type] -> [Term] -> Term)
etaExpand = def "etaExpand" $
  doc "A partial application of a definition or primitive, as nested lambdas around a full one. Arguments which take work are bound first, so that they are evaluated once and not at each call." $
  lambda "name" $ lambda "ts" $ lambda "targs" $ lambda "args" $
    "vars" <~ (project _TypeScheme _TypeScheme_variables @@ var "ts") $
    "known" <~ (Equality.equal (Lists.length (var "targs")) (Lists.length (var "vars"))) $
    "subst" <~ (wrap _TypeSubst (Maps.fromList (Lists.zip (var "vars") (var "targs")))) $
    "doms" <~ (Lists.drop
         (Lists.length (var "args"))
         (Lists.take
            (Arity.typeSchemeArity @@ var "ts")
            (Arity.uncurryType @@ (project _TypeScheme _TypeScheme_body @@ var "ts")))) $
    "fun" <~ (applyTypes @@ (inject _Term _Term_variable (var "name")) @@ var "targs") $
    "free" <~ (Sets.unions (Lists.map (asTerm Variables.freeVariablesInTerm) (var "args"))) $
    "bound" <~ (Lists.foldl
         (lambda "acc" $ lambda "arg" $
            Logic.ifElse
              (isCheapTerm @@ var "arg")
              (pair (Pairs.first (var "acc")) (Lists.concat2 (Pairs.second (var "acc")) (list [var "arg"])))
              ("v" <~ (Variables.freshNameAvoiding
                    @@ (wrap _Name (string "arg"))
                    @@ (Sets.union
                          (var "free")
                          (Sets.fromList
                             (Lists.map (project _Binding _Binding_name) (Pairs.first (var "acc")))))) $
               pair
                 (Lists.concat2
                    (Pairs.first (var "acc"))
                    (list
                       [
                         record _Binding
                           [
                             _Binding_name>>: var "v",
                             _Binding_term>>: var "arg",
                             _Binding_typeScheme>>: nothing]]))
                 (Lists.concat2 (Pairs.second (var "acc")) (list [inject _Term _Term_variable (var "v")]))))
         (pair (list ([] :: [TypedTerm Binding])) (list ([] :: [TypedTerm Term])))
         (var "args")) $
    "params" <~ (Lists.foldl
         (lambda "acc" $ lambda "dom" $
            Lists.concat2
              (var "acc")
              (list
                 [
                   pair
                     (Variables.freshNameAvoiding
                        @@ (wrap _Name (string "x"))
                        @@ (Sets.union
                              (var "free")
                              (Sets.fromList (Lists.map (reify Pairs.first) (var "acc")))))
                     (var "dom")]))
         (list ([] :: [TypedTerm (Name, Type)]))
         (var "doms")) $
    "body" <~ (Lists.foldl
         (lambda "acc" $ lambda "p" $
            inject _Term _Term_lambda
              (record _Lambda
                 [
                   _Lambda_parameter>>: Pairs.first (var "p"),
                   _Lambda_domain>>:
                     Logic.ifElse
                       (var "known")
                       (just (Substitution.substInType @@ var "subst" @@ (Pairs.second (var "p"))))
                       nothing,
                   _Lambda_body>>: var "acc"]))
         (applyTerm
            @@ var "fun"
            @@ (Lists.concat2
                  (Pairs.second (var "bound"))
                  (Lists.map (lambda "p" $ inject _Term _Term_variable (Pairs.first (var "p"))) (var "params"))))
         (Lists.reverse (var "params"))) $
    Logic.ifElse
      (Lists.isEmpty (Pairs.first (var "bound")))
      (var "body")
      (inject _Term _Term_let
         (record _Let [_Let_bindings>>: Pairs.first (var "bound"), _Let_body>>: var "body"]))

-- | A key for a field of a type, or for the body of a wrapped type, see 'wrappedField'
fieldKey :: TypedTermDefinition (Name -> Name -> Name)
fieldKey = def "fieldKey" $
  doc "A key for a field of a type, or for the body of a wrapped type, see 'wrappedField'" $
  lambda "tname" $ lambda "fname" $
    wrap _Name (Strings.concat (list [unwrap _Name @@ var "tname", string ".", unwrap _Name @@ var "fname"]))

-- | The parameters of a definition with their types, its result type and its body. The type decides how many parameters there are; a term with fewer lambdas is applied to the missing ones.
functionParts :: TypedTermDefinition (S.Set Name -> Type -> Term -> ([(Name, Type)], (Type, Term)))
functionParts = def "functionParts" $
  doc "The parameters of a definition with their types, its result type and its body. The type decides how many parameters there are; a term with fewer lambdas is applied to the missing ones." $
  lambda "used" $ lambda "typ" $ lambda "term" $
    match _Type
      (Strip.deannotateType @@ var "typ")
      (Just (pair (list ([] :: [TypedTerm (Name, Type)])) (pair (var "typ") (var "term"))))
      [
        _Type_function>>:
          lambda "ft" $
            "dterm" <~ (Strip.deannotateAndDetypeTerm @@ var "term") $
            "withParameter" <~ (lambda "param" $ lambda "body" $
                 "rest" <~ (functionParts
                      @@ (Sets.insert (var "param") (var "used"))
                      @@ (project _FunctionType _FunctionType_codomain @@ var "ft")
                      @@ var "body") $
                 pair
                   (Lists.cons
                      (pair (var "param") (project _FunctionType _FunctionType_domain @@ var "ft"))
                      (Pairs.first (var "rest")))
                   (Pairs.second (var "rest"))) $
            match _Term
              (var "dterm")
              (Just
                 ("param" <~ (Variables.freshNameAvoiding
                       @@ (wrap _Name (string "x"))
                       @@ (Sets.union (var "used") (Variables.freeVariablesInTerm @@ var "dterm"))) $
                  var "withParameter"
                    @@ var "param"
                    @@ (inject _Term _Term_application
                          (record _Application
                             [
                               _Application_function>>: var "term",
                               _Application_argument>>: inject _Term _Term_variable (var "param")]))))
              [
                _Term_lambda>>:
                  lambda "lam" $
                    var "withParameter"
                      @@ (project _Lambda _Lambda_parameter @@ var "lam")
                      @@ (project _Lambda _Lambda_body @@ var "lam")]]

-- | The type scheme of a term definition or primitive, or none for a local name
globalTypeScheme :: TypedTermDefinition (Graph -> Name -> Maybe TypeScheme)
globalTypeScheme = def "globalTypeScheme" $
  doc "The type scheme of a term definition or primitive, or none for a local name" $
  lambda "g" $ lambda "name" $
    Logic.ifElse
      (isLocalName @@ var "name")
      nothing
      (Optionals.match
         (Maps.lookup (var "name") (project _Graph _Graph_primitives @@ var "g"))
         (Maps.lookup (var "name") (project _Graph _Graph_boundTypes @@ var "g"))
         (lambda "prim" $
            just
              (Scoping.termSignatureToTypeScheme
                 @@ (project _PrimitiveDefinition _PrimitiveDefinition_signature
                       @@ (project _Primitive _Primitive_definition @@ var "prim")))))

-- | Lift the local bindings which cannot be Rust locals out of a term definition, as definitions of their own: a closure cannot call itself, directly or through others, and a local cannot be polymorphic. What such a binding captures becomes a parameter.
hoistTermDefinition :: TypedTermDefinition (Graph -> TermDefinition -> [TermDefinition])
hoistTermDefinition = def "hoistTermDefinition" $
  doc "Lift the local bindings which cannot be Rust locals out of a term definition, as definitions of their own: a closure cannot call itself, directly or through others, and a local cannot be polymorphic. What such a binding captures becomes a parameter." $
  lambda "g" $ lambda "tdef" $
    "toBinding" <~ (lambda "name" $
         record _Binding
           [
             _Binding_name>>: var "name",
             _Binding_term>>:
               Variables.unshadowVariables @@ (project _TermDefinition _TermDefinition_body @@ var "tdef"),
             _Binding_typeScheme>>:
               Optionals.map
                 (asTerm Scoping.termSignatureToTypeScheme)
                 (project _TermDefinition _TermDefinition_signature @@ var "tdef")]) $
    "parent" <~ (wrap _Name
         (Strings.concat2
            (unwrap _Name @@ (project _TermDefinition _TermDefinition_name @@ var "tdef"))
            (string "Local"))) $
    "hoisted" <~ (project _Let _Let_bindings
         @@ (Hoisting.hoistLetBindingsWithPredicate
               @@ (lambda "_" $ boolean True)
               @@ (lambda "g2" $ lambda "b" $
                     Logic.or
                       (Hoisting.bindingIsPolymorphic @@ var "b")
                       (Sets.member
                          (project _Binding _Binding_name @@ var "b")
                          (reachableLocals
                             @@ var "g2"
                             @@ Sets.empty
                             @@ (project _Binding _Binding_term @@ var "b"))))
               @@ var "g"
               @@ (record _Let
                     [
                       _Let_bindings>>: list [var "toBinding" @@ var "parent"],
                       _Let_body>>: injectUnit _Term _Term_unit]))) $
    Lists.map
      (lambda "b" $
         Logic.ifElse
           (Equality.equal (project _Binding _Binding_name @@ var "b") (var "parent"))
           (record _TermDefinition
              [
                _TermDefinition_name>>: project _TermDefinition _TermDefinition_name @@ var "tdef",
                _TermDefinition_metadata>>: project _TermDefinition _TermDefinition_metadata @@ var "tdef",
                _TermDefinition_signature>>: project _TermDefinition _TermDefinition_signature @@ var "tdef",
                _TermDefinition_body>>: project _Binding _Binding_term @@ var "b"])
           (record _TermDefinition
              [
                _TermDefinition_name>>: project _Binding _Binding_name @@ var "b",
                _TermDefinition_metadata>>: nothing,
                _TermDefinition_signature>>:
                  Optionals.map
                    (asTerm Scoping.typeSchemeToTermSignature)
                    (project _Binding _Binding_typeScheme @@ var "b"),
                _TermDefinition_body>>: project _Binding _Binding_term @@ var "b"]))
      (var "hoisted")

-- | Whether evaluating a term does no work worth deferring or sharing: a variable, a lambda, or a trivial term
isCheapTerm :: TypedTermDefinition (Term -> Bool)
isCheapTerm = def "isCheapTerm" $
  doc "Whether evaluating a term does no work worth deferring or sharing: a variable, a lambda, or a trivial term" $
  lambda "term" $
    match _Term
      (Strip.deannotateAndDetypeTerm @@ var "term")
      (Just (Predicates.isTrivialTerm @@ var "term"))
      [
        _Term_lambda>>: lambda "_" $ boolean True,
        _Term_list>>: lambda "els" $ Lists.isEmpty (var "els"),
        _Term_variable>>: lambda "_" $ boolean True]

-- | Whether a name is local to a definition, i.e. a lambda parameter or a let binding, rather than qualified by a module
isLocalName :: TypedTermDefinition (Name -> Bool)
isLocalName = def "isLocalName" $
  doc "Whether a name is local to a definition, i.e. a lambda parameter or a let binding, rather than qualified by a module" $
  lambda "name" $ Optionals.isNone (Names.moduleNameOf @@ var "name")

-- | Whether a union variant carries no value. An empty record counts as unit.
isUnitVariantType :: TypedTermDefinition (Type -> Bool)
isUnitVariantType = def "isUnitVariantType" $
  doc "Whether a union variant carries no value. An empty record counts as unit." $
  lambda "t" $
    match _Type
      (Strip.deannotateType @@ var "t")
      (Just (boolean False))
      [_Type_unit>>: lambda "_" $ boolean True, _Type_record>>: lambda "rt" $ Lists.isEmpty (var "rt")]

-- | Which parameters of a term definition or primitive are lazy. Only primitives have lazy parameters.
lazyParameters :: TypedTermDefinition (Graph -> Name -> Int -> [Bool])
lazyParameters = def "lazyParameters" $
  doc "Which parameters of a term definition or primitive are lazy. Only primitives have lazy parameters." $
  lambda "g" $ lambda "name" $ lambda "arity" $
    Optionals.match
      (Maps.lookup (var "name") (project _Graph _Graph_primitives @@ var "g"))
      (Lists.replicate (var "arity") (boolean False))
      (lambda "prim" $
         Lists.map
           (project _Parameter _Parameter_isLazy)
           (project _TermSignature _TermSignature_parameters
              @@ (project _PrimitiveDefinition _PrimitiveDefinition_signature
                    @@ (project _Primitive _Primitive_definition @@ var "prim"))))

-- | The local names which occur free in a term, in order
localNamesIn :: TypedTermDefinition (Term -> [Name])
localNamesIn = def "localNamesIn" $
  doc "The local names which occur free in a term, in order" $
  lambda "term" $
    Lists.filter (asTerm isLocalName) (Sets.toList (Variables.freeVariablesInTerm @@ var "term"))

-- | The type of a union variant
requireVariantType :: TypedTermDefinition (Graph -> Name -> Name -> Either Error Type)
requireVariantType = def "requireVariantType" $
  doc "The type of a union variant" $
  lambda "g" $ lambda "tname" $ lambda "fname" $
    Optionals.match
      (Lists.find
         (lambda "ft" $ Equality.equal (project _FieldType _FieldType_name @@ var "ft") (var "fname"))
         (unionFields @@ var "g" @@ var "tname"))
      (left
         (inject _Error _Error_other
            (wrap _OtherError
               (Strings.concat
                  (list
                     [
                       string "unknown union variant: ",
                       unwrap _Name @@ var "tname",
                       string ".",
                       unwrap _Name @@ var "fname"])))))
      (lambda "ft" $ right (project _FieldType _FieldType_type @@ var "ft"))

-- | Copy the given local names for a closure which takes them over. Copies share, so this costs little.
rustCapture :: TypedTermDefinition ([Name] -> R.Expression -> R.Expression)
rustCapture = def "rustCapture" $
  doc "Copy the given local names for a closure which takes them over. Copies share, so this costs little." $
  lambda "names" $ lambda "expr" $
    rustBlock
      @@ (Lists.map
            (lambda "n" $
               rustLetStatement
                 @@ (rustLocalName @@ var "n")
                 @@ nothing
                 @@ (rustClone @@ (rustExprPath @@ (rustLocalName @@ var "n"))))
            (var "names"))
      @@ var "expr"

-- | A copy of an expression
rustClone :: TypedTermDefinition (R.Expression -> R.Expression)
rustClone = def "rustClone" $
  doc "A copy of an expression" $
  lambda "expr" $ rustMethodCall @@ var "expr" @@ string "clone" @@ list ([] :: [TypedTerm R.Expression])

-- | The path of a named type, used as a constructor
rustConstructorPath :: TypedTermDefinition (Name -> R.Expression)
rustConstructorPath = def "rustConstructorPath" $
  doc "The path of a named type, used as a constructor" $
  lambda "tname" $
    rustExprPathWith
      @@ (rustModulePath @@ var "tname")
      @@ (rustTypeName @@ var "tname")
      @@ list ([] :: [TypedTerm R.Type])

-- | A path expression with generic arguments, if any, on its last segment
rustExprPathWith :: TypedTermDefinition ([String] -> String -> [R.Type] -> R.Expression)
rustExprPathWith = def "rustExprPathWith" $
  doc "A path expression with generic arguments, if any, on its last segment" $
  lambda "prefix" $ lambda "name" $ lambda "targs" $
    inject R._Expression R._Expression_path
      (record R._ExprPath
         [
           R._ExprPath_global>>: boolean False,
           R._ExprPath_segments>>:
             Lists.concat2
               (Lists.map
                  (lambda "s" $ rustSegment @@ var "s" @@ list ([] :: [TypedTerm R.Type]))
                  (var "prefix"))
               (list [rustSegment @@ var "name" @@ var "targs"])])

-- | A pattern which binds one name
rustIdentPattern :: TypedTermDefinition (String -> R.Pattern)
rustIdentPattern = def "rustIdentPattern" $
  doc "A pattern which binds one name" $
  lambda "name" $
    inject R._Pattern R._Pattern_identifier
      (record R._IdentifierPattern
         [
           R._IdentifierPattern_name>>: var "name",
           R._IdentifierPattern_mutable>>: boolean False,
           R._IdentifierPattern_atPattern>>: nothing])

-- | A conditional expression, given the condition and both branches
rustIf :: TypedTermDefinition ([R.Expression] -> Maybe R.Expression)
rustIf = def "rustIf" $
  doc "A conditional expression, given the condition and both branches" $
  lambda "args" $
    "toBlock" <~ (lambda "expr" $
         match R._Expression
           (var "expr")
           (Just
              (record R._Block
                 [
                   R._Block_statements>>: list ([] :: [TypedTerm R.Statement]),
                   R._Block_expression>>: just (var "expr")]))
           [R._Expression_block>>: lambda "b" $ var "b"]) $
    Optionals.bind
      (Lists.at (int32 0) (var "args"))
      (lambda "cond" $
         Optionals.bind
           (Lists.at (int32 1) (var "args"))
           (lambda "then" $
              Optionals.map
                (lambda "else" $
                   inject R._Expression R._Expression_if
                     (record R._IfExpr
                        [
                          R._IfExpr_condition>>: inject R._IfCondition R._IfCondition_bool (var "cond"),
                          R._IfExpr_thenBlock>>: var "toBlock" @@ var "then",
                          R._IfExpr_elseBranch>>:
                            just
                              (match R._Expression
                                 (var "else")
                                 (Just
                                    (inject R._Expression R._Expression_block (var "toBlock" @@ var "else")))
                                 [R._Expression_if>>: lambda "_" $ var "else"])]))
                (Lists.at (int32 2) (var "args"))))

-- | Let statement: let name: type = expr;
rustLetStatement :: TypedTermDefinition (String -> Maybe R.Type -> R.Expression -> R.Statement)
rustLetStatement = def "rustLetStatement" $
  doc "Let statement: let name: type = expr;" $
  lambda "name" $ lambda "typ" $ lambda "expr" $
    inject R._Statement R._Statement_let
      (record R._LetStatement
         [
           R._LetStatement_pattern>>: rustIdentPattern @@ var "name",
           R._LetStatement_mutable>>: boolean False,
           R._LetStatement_type>>: var "typ",
           R._LetStatement_init>>: just (var "expr")])

-- | The name of a lambda parameter or let binding, as a Rust identifier. Hydra allows primes in such names, and Rust does not.
rustLocalName :: TypedTermDefinition (Name -> String)
rustLocalName = def "rustLocalName" $
  doc "The name of a lambda parameter or let binding, as a Rust identifier. Hydra allows primes in such names, and Rust does not." $
  lambda "name" $
    Logic.ifElse
      (Equality.equal (unwrap _Name @@ var "name") (string "_"))
      (string "_")
      (rustIdent
         @@ (Formatting.convertCaseCamelToLowerSnake
               @@ (Formatting.nonAlnumToUnderscores @@ (unwrap _Name @@ var "name"))))

-- | Method call expression
rustMethodCall :: TypedTermDefinition (R.Expression -> String -> [R.Expression] -> R.Expression)
rustMethodCall = def "rustMethodCall" $
  doc "Method call expression" $
  lambda "expr" $ lambda "name" $ lambda "args" $
    inject R._Expression R._Expression_methodCall
      (record R._MethodCallExpr
         [
           R._MethodCallExpr_receiver>>: rustOperand @@ var "expr",
           R._MethodCallExpr_method>>: var "name",
           R._MethodCallExpr_turbofish>>: list ([] :: [TypedTerm R.Type]),
           R._MethodCallExpr_args>>: var "args"])

-- | The Rust modules which contain a qualified name, from the crate root. The standard primitives are in the runtime crate.
rustModulePath :: TypedTermDefinition (Name -> [String])
rustModulePath = def "rustModulePath" $
  doc "The Rust modules which contain a qualified name, from the crate root. The standard primitives are in the runtime crate." $
  lambda "name" $
    "parts" <~ (Strings.splitOn (string ".") (unwrap _Name @@ var "name")) $
    "modules" <~ (Lists.reverse (Lists.drop (int32 1) (Lists.reverse (var "parts")))) $
    Logic.ifElse
      (Equality.equal
         (Lists.take (int32 3) (var "modules"))
         (list [string "hydra", string "core", string "lib"]))
      (Lists.concat2
         (list [string "hydra_rt", string "lib"])
         (Lists.map (asTerm rustFieldName) (Lists.drop (int32 3) (var "modules"))))
      (Lists.cons (string "crate") (Lists.map (asTerm rustFieldName) (var "modules")))

-- | An expression in parentheses, unless it can be the receiver of a method call or the subject of a match as it is
rustOperand :: TypedTermDefinition (R.Expression -> R.Expression)
rustOperand = def "rustOperand" $
  doc "An expression in parentheses, unless it can be the receiver of a method call or the subject of a match as it is" $
  lambda "expr" $
    match R._Expression
      (var "expr")
      (Just (inject R._Expression R._Expression_paren (var "expr")))
      [
        R._Expression_call>>: lambda "_" $ var "expr",
        R._Expression_fieldAccess>>: lambda "_" $ var "expr",
        R._Expression_methodCall>>: lambda "_" $ var "expr",
        R._Expression_path>>: lambda "_" $ var "expr",
        R._Expression_tupleIndex>>: lambda "_" $ var "expr"]

-- | A function or value from the hydra-rt runtime crate
rustRtPath :: TypedTermDefinition (String -> [R.Type] -> R.Expression)
rustRtPath = def "rustRtPath" $
  doc "A function or value from the hydra-rt runtime crate" $
  lambda "name" $ lambda "targs" $ rustExprPathWith @@ list [string "hydra_rt"] @@ var "name" @@ var "targs"

-- | A path segment, with generic arguments, if any
rustSegment :: TypedTermDefinition (String -> [R.Type] -> R.PathSegment)
rustSegment = def "rustSegment" $
  doc "A path segment, with generic arguments, if any" $
  lambda "name" $ lambda "args" $
    record R._PathSegment
      [
        R._PathSegment_name>>: var "name",
        R._PathSegment_arguments>>:
          Logic.ifElse
            (Lists.isEmpty (var "args"))
            (injectUnit R._GenericArguments R._GenericArguments_none)
            (inject R._GenericArguments R._GenericArguments_angleBracketed
               (record R._AngleBracketedArgs
                  [
                    R._AngleBracketedArgs_args>>:
                      Lists.map (lambda "a" $ inject R._GenericArg R._GenericArg_type (var "a")) (var "args")]))]

-- | Store a value in a field, behind a pointer if the field has one
rustStore :: TypedTermDefinition (S.Set Name -> Name -> Name -> R.Expression -> R.Expression)
rustStore = def "rustStore" $
  doc "Store a value in a field, behind a pointer if the field has one" $
  lambda "boxed" $ lambda "tname" $ lambda "fname" $ lambda "expr" $
    Logic.ifElse
      (Sets.member (fieldKey @@ var "tname" @@ var "fname") (var "boxed"))
      (rustCall
         @@ (rustExprPathWith
               @@ list [string "hydra_rt", string "P"]
               @@ string "new"
               @@ list ([] :: [TypedTerm R.Type]))
         @@ list [var "expr"])
      (var "expr")

-- | A reference to a term definition or primitive, with its type arguments, if any
rustTermPath :: TypedTermDefinition (Name -> [R.Type] -> R.Expression)
rustTermPath = def "rustTermPath" $
  doc "A reference to a term definition or primitive, with its type arguments, if any" $
  lambda "name" $ lambda "targs" $
    rustExprPathWith
      @@ (rustModulePath @@ var "name")
      @@ (rustFieldName @@ (Names.localNameOf @@ var "name"))
      @@ var "targs"

-- | The declaration of a type parameter, with a bound for each class which its constraints name, or else the one bound which all type parameters share
rustTypeParameter :: TypedTermDefinition (M.Map Name TypeVariableConstraints -> Name -> R.GenericParam)
rustTypeParameter = def "rustTypeParameter" $
  doc "The declaration of a type parameter, with a bound for each class which its constraints name, or else the one bound which all type parameters share" $
  lambda "constraints" $ lambda "v" $
    "traits" <~ (Optionals.match
         (Maps.lookup (var "v") (var "constraints"))
         (list ([] :: [TypedTerm String]))
         (lambda "vc" $
            Optionals.givens
              (Lists.map
                 (lambda "c" $
                    match _TypeClassConstraint
                      (var "c")
                      Nothing
                      [
                        _TypeClassConstraint_simple>>:
                          lambda "name" $ Maps.lookup (var "name") (asTerm rustClassTraits)])
                 (Sets.toList (project _TypeVariableConstraints _TypeVariableConstraints_classes @@ var "vc"))))) $
    record R._GenericParam
      [
        R._GenericParam_name>>: Formatting.capitalize @@ (unwrap _Name @@ var "v"),
        R._GenericParam_bounds>>:
          Lists.map
            (lambda "name" $
               inject R._TypeParamBound R._TypeParamBound_trait
                 (record R._PathType
                    [
                      R._PathType_global>>: boolean False,
                      R._PathType_segments>>:
                        list
                          [
                            rustSegment @@ string "hydra_rt" @@ list ([] :: [TypedTerm R.Type]),
                            rustSegment @@ var "name" @@ list ([] :: [TypedTerm R.Type])]]))
            (Logic.ifElse (Lists.isEmpty (var "traits")) (list [string "Value"]) (var "traits"))]

-- | A copy of the value behind a pointer
rustUnbox :: TypedTermDefinition (R.Expression -> R.Expression)
rustUnbox = def "rustUnbox" $
  doc "A copy of the value behind a pointer" $
  lambda "expr" $ rustClone @@ (inject R._Expression R._Expression_dereference (var "expr"))

-- | The arm for the variants which a case statement leaves out. It has no value for them, so reaching this arm is an error.
rustUnreachableArm :: TypedTermDefinition (Name -> R.MatchArm)
rustUnreachableArm = def "rustUnreachableArm" $
  doc "The arm for the variants which a case statement leaves out. It has no value for them, so reaching this arm is an error." $
  lambda "tname" $
    record R._MatchArm
      [
        R._MatchArm_pattern>>: injectUnit R._Pattern R._Pattern_wildcard,
        R._MatchArm_guard>>: nothing,
        R._MatchArm_body>>:
          inject R._Expression R._Expression_macro
            (record R._MacroInvocation
               [
                 R._MacroInvocation_path>>: list [string "unreachable"],
                 R._MacroInvocation_delimiter>>: injectUnit R._MacroDelimiter R._MacroDelimiter_paren,
                 R._MacroInvocation_tokens>>:
                   RustSerdeSource.rustStringLiteral
                     @@ (Strings.concat2 (string "no case for this variant of ") (unwrap _Name @@ var "tname"))])]

-- | The path of a union variant
rustVariantPath :: TypedTermDefinition (Name -> Name -> R.ExprPath)
rustVariantPath = def "rustVariantPath" $
  doc "The path of a union variant" $
  lambda "tname" $ lambda "fname" $
    record R._ExprPath
      [
        R._ExprPath_global>>: boolean False,
        R._ExprPath_segments>>:
          Lists.concat2
            (Lists.map
               (lambda "s" $ rustSegment @@ var "s" @@ list ([] :: [TypedTerm R.Type]))
               (rustModulePath @@ var "tname"))
            (list
               [
                 rustSegment @@ (rustTypeName @@ var "tname") @@ list ([] :: [TypedTerm R.Type]),
                 rustSegment
                   @@ (rustIdent @@ (Formatting.capitalize @@ (unwrap _Name @@ var "fname")))
                   @@ list ([] :: [TypedTerm R.Type])])]

-- | Let bindings in dependency order. A recursive binding cannot be a Rust local.
sortBindings :: TypedTermDefinition ([Binding] -> Either Error [Binding])
sortBindings = def "sortBindings" $
  doc "Let bindings in dependency order. A recursive binding cannot be a Rust local." $
  lambda "bindings" $
    "byName" <~ (Maps.fromList
         (Lists.map (lambda "b" $ pair (project _Binding _Binding_name @@ var "b") (var "b")) (var "bindings"))) $
    "components" <~ (Sorting.topologicalSortComponents
         @@ (Lists.map
               (lambda "b" $
                  pair
                    (project _Binding _Binding_name @@ var "b")
                    (Sets.toList
                       (Variables.freeVariablesInTerm @@ (project _Binding _Binding_term @@ var "b"))))
               (var "bindings"))) $
    "isRecursive" <~ (lambda "n" $
         Optionals.match
           (Maps.lookup (var "n") (var "byName"))
           (boolean False)
           (lambda "b" $
              Sets.member
                (var "n")
                (Variables.freeVariablesInTerm @@ (project _Binding _Binding_term @@ var "b")))) $
    "recursive" <~ (Lists.filter
         (lambda "comp" $
            Logic.or
              (Ordering.gt (Lists.length (var "comp")) (int32 1))
              (Lists.foldl
                 (lambda "acc" $ lambda "n" $ Logic.or (var "acc") (var "isRecursive" @@ var "n"))
                 (boolean False)
                 (var "comp")))
         (var "components")) $
    Logic.ifElse
      (Lists.isEmpty (var "recursive"))
      (right
         (Optionals.givens
            (Lists.map (lambda "n" $ Maps.lookup (var "n") (var "byName")) (Lists.concat (var "components")))))
      (left
         (inject _Error _Error_other
            (wrap _OtherError
               (Strings.concat2
                  (string "recursive let bindings: ")
                  (Strings.join (string ", ") (Lists.map (unwrap _Name) (Lists.concat (var "recursive"))))))))

-- | The type arguments applied to a term, outermost last
typeArguments :: TypedTermDefinition (Term -> [Type])
typeArguments = def "typeArguments" $
  doc "The type arguments applied to a term, outermost last" $
  lambda "term" $
    match _Term
      (Strip.deannotateTerm @@ var "term")
      (Just (list ([] :: [TypedTerm Type])))
      [
        _Term_typeApplication>>:
          lambda "ta" $
            Lists.concat2
              (typeArguments @@ (project _TypeApplicationTerm _TypeApplicationTerm_body @@ var "ta"))
              (list [project _TypeApplicationTerm _TypeApplicationTerm_type @@ var "ta"])]

-- | The number of type parameters of a type definition, whether they are in the scheme or in the type
typeParameterCount :: TypedTermDefinition (TypeScheme -> Int)
typeParameterCount = def "typeParameterCount" $
  doc "The number of type parameters of a type definition, whether they are in the scheme or in the type" $
  lambda "ts" $
    Math.add
      (Lists.length (project _TypeScheme _TypeScheme_variables @@ var "ts"))
      (Lists.length (Pairs.first (splitForalls @@ (project _TypeScheme _TypeScheme_body @@ var "ts"))))

-- | The variants of a union type, or none if the type is unknown or not a union
unionFields :: TypedTermDefinition (Graph -> Name -> [FieldType])
unionFields = def "unionFields" $
  doc "The variants of a union type, or none if the type is unknown or not a union" $
  lambda "g" $ lambda "tname" $
    Optionals.match
      (Maps.lookup (var "tname") (project _Graph _Graph_schemaTypes @@ var "g"))
      (list ([] :: [TypedTerm FieldType]))
      (lambda "ts" $
         match _Type
           (Pairs.second (splitForalls @@ (project _TypeScheme _TypeScheme_body @@ var "ts")))
           (Just (list ([] :: [TypedTerm FieldType])))
           [_Type_union>>: lambda "fields" $ var "fields"])

-- | The name under which the body of a wrapped type appears in a 'fieldKey'
wrappedField :: TypedTermDefinition (Name)
wrappedField = def "wrappedField" $
  doc "The name under which the body of a wrapped type appears in a 'fieldKey'" $
  wrap _Name (string "0")

-- | The type parameters of a type definition, whether they are in the scheme or in the type, which its body does not mention
phantomParameters :: TypedTermDefinition (TypeScheme -> [Name])
phantomParameters = def "phantomParameters" $
  doc "The type parameters of a type definition, whether they are in the scheme or in the type, which its body does not mention" $
  lambda "ts" $
    "split" <~ (splitForalls @@ (project _TypeScheme _TypeScheme_body @@ var "ts")) $
    "used" <~ (Variables.freeVariablesInType @@ (Pairs.second (var "split"))) $
    Lists.filter
      (lambda "v" $ Logic.not (Sets.member (var "v") (var "used")))
      (Lists.concat2 (project _TypeScheme _TypeScheme_variables @@ var "ts") (Pairs.first (var "split")))

-- | The local names which a term refers to, directly or through the let bindings in scope, in addition to those already seen
reachableLocals :: TypedTermDefinition (Graph -> S.Set Name -> Term -> S.Set Name)
reachableLocals = def "reachableLocals" $
  doc "The local names which a term refers to, directly or through the let bindings in scope, in addition to those already seen" $
  lambda "g" $ lambda "seen" $ lambda "term" $
    Lists.foldl
      (lambda "acc" $ lambda "name" $
         Logic.ifElse
           (Sets.member (var "name") (var "acc"))
           (var "acc")
           (Optionals.match
              (Maps.lookup (var "name") (project _Graph _Graph_boundTerms @@ var "g"))
              (Sets.insert (var "name") (var "acc"))
              (reachableLocals @@ var "g" @@ (Sets.insert (var "name") (var "acc")))))
      (var "seen")
      (localNamesIn @@ var "term")

-- | The kernel types which primitives mention, so that the runtime crate has to define them. Their generated names are aliases.
runtimeTypes :: TypedTermDefinition (S.Set Name)
runtimeTypes = def "runtimeTypes" $
  doc "The kernel types which primitives mention, so that the runtime crate has to define them. Their generated names are aliases." $
  Sets.fromList (list [wrap _Name (string "hydra.core.util.Comparison")])

-- | The traits of the runtime crate which stand for those type classes which have operations of their own. Equality and ordering are part of the bound which all type parameters share.
rustClassTraits :: TypedTermDefinition (M.Map Name String)
rustClassTraits = def "rustClassTraits" $
  doc "The traits of the runtime crate which stand for those type classes which have operations of their own. Equality and ordering are part of the bound which all type parameters share." $
  Maps.fromList
    (list
       [
         pair (wrap _Name (string "integral")) (string "Integral"),
         pair (wrap _Name (string "numeric")) (string "Numeric")])

-- | The marker which a value of a type needs in addition to its fields if the type has phantom parameters
rustPhantoms :: TypedTermDefinition (Graph -> Name -> [R.Expression])
rustPhantoms = def "rustPhantoms" $
  doc "The marker which a value of a type needs in addition to its fields if the type has phantom parameters" $
  lambda "g" $ lambda "tname" $
    "unused" <~ (Optionals.match
         (Maps.lookup (var "tname") (project _Graph _Graph_schemaTypes @@ var "g"))
         (list ([] :: [TypedTerm Name]))
         (asTerm phantomParameters)) $
    Logic.ifElse
      (Lists.isEmpty (var "unused"))
      (list ([] :: [TypedTerm R.Expression]))
      (list
         [
           rustExprPathWith
             @@ list [string "std", string "marker"]
             @@ string "PhantomData"
             @@ list ([] :: [TypedTerm R.Type])])
