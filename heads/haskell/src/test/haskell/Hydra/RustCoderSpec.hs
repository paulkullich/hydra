{-
stack ghci hydra:lib hydra:hydra-test

Test.Hspec.hspec Hydra.RustCoderSpec.spec
-}

module Hydra.RustCoderSpec where

import Hydra.Kernel
import qualified Hydra.Rust.Coder as Coder

import Hydra.ExtCoderTestSupport
import Hydra.TestUtils

import qualified Data.List as L
import qualified Data.Map as M
import qualified Data.Set as S
import qualified Test.Hspec as H


-- | Golden-output tests for the Rust generation coder (#816), rendered through the real
-- `moduleToRust` entry point (encode definitions -> Serde -> printExpr).
-- The expectations are the intended output (#862).
spec :: H.Spec
spec = H.describe "Rust.Coder.moduleToRust golden output (#816)" $ do

  H.it "generates a record type" $ do
    generated [personRecord] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]",
      "pub struct Person {",
      "  pub name: hydra_rt::Str,",
      "  pub age: i32,",
      "  pub active: Option<bool>}"])]

  H.it "generates a union type" $ do
    generated [shapeUnion] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]",
      "pub enum Shape {",
      "  Label(hydra_rt::Str),",
      "  Size(i32)}"])]

  H.it "boxes recursive fields, uses full paths and escapes keywords" $ do
    generated [nodeRecord, treeUnion] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      derives,
      "pub struct Node {",
      "  pub r#type: hydra_rt::Str,",
      "  pub left: hydra_rt::P<crate::example::shapes::Tree>,",
      "  pub children: hydra_rt::List<crate::example::shapes::Tree>}",
      "",
      derives,
      "pub enum Tree {",
      "  Leaf(i32),",
      "  Node(hydra_rt::P<crate::example::shapes::Node>)}"])]

  H.it "declares type parameters" $ do
    generated [holderRecord] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      derives,
      "pub struct Holder<A: hydra_rt::Value> {",
      "  pub value: A}"])]

  H.it "marks an unused type parameter" $ do
    generated [taggedWrap] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      derives,
      "pub struct Tagged<A: hydra_rt::Value>(pub hydra_rt::Str, pub std::marker::PhantomData<A>);"])]

  H.it "maps floats to totally ordered wrappers" $ do
    generated [measureRecord] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      derives,
      "pub struct Measure {",
      "  pub narrow: hydra_rt::F32,",
      "  pub wide: hydra_rt::F64}"])]

  H.it "maps either to the runtime type" $ do
    generated [outcomeWrap] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      derives,
      "pub struct Outcome(pub hydra_rt::Either<hydra_rt::Str, i32>);"])]

  H.it "maps big integers and decimals to runtime types" $ do
    generated [exactRecord] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      derives,
      "pub struct Exact {",
      "  pub whole: hydra_rt::BigInt,",
      "  pub part: hydra_rt::Decimal}"])]

  H.it "puts the pointer around a whole optional field" $ do
    generated [chainRecord] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      derives,
      "pub struct Chain {",
      "  pub next: hydra_rt::P<Option<crate::example::shapes::Chain>>}"])]

  H.it "generates a generic function" $ do
    generated [sameTerm] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "pub fn same <A: hydra_rt::Value> (x: A) -> A {",
      "  x.clone()}"])]

  H.it "escapes string literals for Rust" $ do
    generated [quoteTerm] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "pub fn quote () -> hydra_rt::Str {",
      "  hydra_rt::Str::from (\"a \\\"b\\\"\\n\\\\\")}"])]

  H.it "copies what a stored function captures" $ do
    generated [alwaysTerm] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "pub fn always (first_value: i32) -> (hydra_rt::Fun<i32, i32>, i32) {",
      "  (",
      "    {",
      "      let first_value = first_value.clone() ;",
      "      hydra_rt::Fun::new (move |other: i32| first_value.clone())},",
      "    first_value.clone())}"])]

  H.it "evaluates let bindings on first use" $ do
    generated [twiceTerm] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "pub fn twice (f: hydra_rt::Fun<i32, i32>, x: i32) -> i32 {",
      "  {",
      "    let once : hydra_rt::Lazy<i32> = {",
      "      let f = f.clone() ;",
      "      let x = x.clone() ;",
      "      hydra_rt::Lazy::new (move || f.call(x.clone()))} ;",
      "    f.call(once.force().clone())}}"])]

  H.it "bounds a type parameter by its type class" $ do
    generated [doubledTerm] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "pub fn doubled <A: hydra_rt::Numeric> (x: A) -> A {",
      "  hydra_rt::lib::math::add::<A> (x.clone(), x.clone())}"])]

  H.it "writes numbers which Rust has no literal for as text" $ do
    generated [numbersTerm] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "pub fn numbers () -> (hydra_rt::F64, hydra_rt::BigInt) {",
      "  (hydra_rt::float64 (\"1.5\"), hydra_rt::bigint (\"-2\"))}"])]

  H.it "hoists local functions which call each other" $ do
    generated [isEvenTerm] `H.shouldBe` M.fromList [("example/shapes.rs", expected [
      "pub fn is_even (n: i32) -> bool {",
      "  crate::example::shapes::is_even_local_even (n.clone())}",
      "",
      "pub fn is_even_local_even (iodd: i32) -> bool {",
      "  if hydra_rt::lib::equality::equal::<i32> (iodd.clone(), 0i32) {",
      "    true} else {",
      "    crate::example::shapes::is_even_local_odd (hydra_rt::lib::math::sub::<i32> (iodd.clone(), 1i32))}}",
      "",
      "pub fn is_even_local_odd (ieven: i32) -> bool {",
      "  if hydra_rt::lib::equality::equal::<i32> (ieven.clone(), 0i32) {",
      "    false} else {",
      "    crate::example::shapes::is_even_local_even (hydra_rt::lib::math::sub::<i32> (ieven.clone(), 1i32))}}"])]

  where
    int32Type = TypeLiteral (LiteralTypeInteger IntegerTypeInt32)
    fun a b = TypeFunction (FunctionType a b)
    mono t = TypeScheme [] t M.empty
    var' = TermVariable . Name
    lam x t b = TermLambda $ Lambda (Name x) (Just t) b
    apply f a = TermApplication $ Application f a

    termDef name ts body = DefinitionTerm $ TermDefinition {
      termDefinitionName = Name name,
      termDefinitionMetadata = Nothing,
      termDefinitionSignature = Just (typeSchemeToTermSignature ts),
      termDefinitionBody = body}

    chainRecord = typeDef "example.shapes.Chain" $ TypeRecord [
      field "next" (TypeOptional (ref "example.shapes.Chain"))]

    sameTerm = termDef "example.shapes.same" (TypeScheme [Name "a"] (fun (ref "a") (ref "a")) M.empty) $
      lam "x" (ref "a") (var' "x")

    quoteTerm = termDef "example.shapes.quote" (mono (TypeLiteral LiteralTypeString)) $
      TermLiteral (LiteralString "a \"b\"\n\\")

    alwaysTerm = termDef "example.shapes.always"
      (mono (fun int32Type (TypePair (PairType (fun int32Type int32Type) int32Type)))) $
      lam "firstValue" int32Type $ TermPair (lam "other" int32Type (var' "firstValue"), var' "firstValue")

    twiceTerm = termDef "example.shapes.twice"
      (mono (fun (fun int32Type int32Type) (fun int32Type int32Type))) $
      lam "f" (fun int32Type int32Type) $ lam "x" int32Type $ TermLet $ Let
        [Binding (Name "once") (apply (var' "f") (var' "x")) (Just (mono int32Type))]
        (apply (var' "f") (var' "once"))

    prim n ts = L.foldl (\t a -> TermTypeApplication (TypeApplicationTerm t a)) (var' ("hydra.core.lib." ++ n)) ts
    int32 n = TermLiteral (LiteralInteger (IntegerValueInt32 n))
    bool = TypeLiteral LiteralTypeBoolean

    doubledTerm = termDef "example.shapes.doubled"
      (TypeScheme [Name "a"] (fun (ref "a") (ref "a")) (M.fromList [
        (Name "a", TypeVariableConstraints (S.fromList [TypeClassConstraintSimple (Name "numeric")]))])) $
      lam "x" (ref "a") $ apply (apply (prim "math.add" [ref "a"]) (var' "x")) (var' "x")

    numbersTerm = termDef "example.shapes.numbers"
      (mono (TypePair (PairType (TypeLiteral (LiteralTypeFloat FloatTypeFloat64))
        (TypeLiteral (LiteralTypeInteger IntegerTypeBigint))))) $
      TermPair (TermLiteral (LiteralFloat (FloatValueFloat64 1.5)), TermLiteral (LiteralInteger (IntegerValueBigint (-2))))

    isEvenTerm = termDef "example.shapes.isEven" (mono (fun int32Type bool)) $
      lam "n" int32Type $ TermLet $ Let
        [Binding (Name "even") (parity True "odd") (Just (mono (fun int32Type bool))),
         Binding (Name "odd") (parity False "even") (Just (mono (fun int32Type bool)))]
        (apply (var' "even") (var' "n"))
    parity base other = lam x int32Type $ apply (apply (apply (prim "logic.ifElse" [bool])
        (apply (apply (prim "equality.equal" [int32Type]) (var' x)) (int32 0)))
        (TermLiteral (LiteralBoolean base)))
        (apply (var' other) (apply (apply (prim "math.sub" [int32Type]) (var' x)) (int32 1)))
      where x = "i" ++ other

    exactRecord = typeDef "example.shapes.Exact" $ TypeRecord [
      field "whole" (TypeLiteral (LiteralTypeInteger IntegerTypeBigint)),
      field "part" (TypeLiteral LiteralTypeDecimal)]

    outcomeWrap = typeDef "example.shapes.Outcome" $ TypeWrap $ TypeEither $
      EitherType (TypeLiteral LiteralTypeString) (TypeLiteral (LiteralTypeInteger IntegerTypeInt32))

    measureRecord = typeDef "example.shapes.Measure" $ TypeRecord [
      field "narrow" (TypeLiteral (LiteralTypeFloat FloatTypeFloat32)),
      field "wide" (TypeLiteral (LiteralTypeFloat FloatTypeFloat64))]

    derives = "#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]"

    ref = TypeVariable . Name

    nodeRecord = typeDef "example.shapes.Node" $ TypeRecord [
      field "type" (TypeLiteral LiteralTypeString),
      field "left" (ref "example.shapes.Tree"),
      field "children" (TypeList (ref "example.shapes.Tree"))]

    treeUnion = typeDef "example.shapes.Tree" $ TypeUnion [
      field "leaf" (TypeLiteral (LiteralTypeInteger IntegerTypeInt32)),
      field "node" (ref "example.shapes.Node")]

    holderRecord = typeDef "example.shapes.Holder" $ TypeForall $ ForallType (Name "a") $ TypeRecord [
      field "value" (ref "a")]

    taggedWrap = typeDef "example.shapes.Tagged" $ TypeForall $ ForallType (Name "a") $
      TypeWrap (TypeLiteral LiteralTypeString)

    generated defs = case mapError (Coder.moduleToRust (fixtureModule defs) defs testContext testGraph) of
      Left e -> error e
      Right m -> m
