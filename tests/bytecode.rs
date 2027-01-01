use std::collections::HashMap;
use std::path::{Path, PathBuf};

use lingmo::bytecode::BytecodeEvaluator;
use lingmo::compiler::Compiler;
use lingmo::evaluator::{GraphEvaluator, NodeCache};
use lingmo::ir::Program;
use lingmo::kernel::{Kernel, ManifoldKernel};
use lingmo::loader::{find_package_root, Loader};
use lingmo::parser::parse;
use lingmo::value::Value;

fn compile(source: &str) -> Program {
    let root = PathBuf::from("<inline>");
    let forms = parse(source, "<inline>").expect("parse");
    let package_root = find_package_root();
    let mut loader = Loader::new(package_root.clone(), package_root, root.clone());
    Compiler::compile(&forms, Path::new("<inline>"), &mut loader, HashMap::new()).expect("compile")
}

#[test]
fn bytecode_matches_graph_evaluator() {
    let program = compile(
        "(part \"p\"
           (if (> 2 1)
             (union (box [10 20 30]) (move [10 0 0] (cylinder :h 30 :r 5)))
             (box [99 99 99])))",
    );
    let kernel = ManifoldKernel;
    let root = program.root.expect("root");
    let graph_cache = NodeCache::new(64, "bytecode-test-graph");
    let mut graph = GraphEvaluator::new(&program, &graph_cache, &kernel);
    let graph_value = graph.eval(root).expect("graph eval");
    let bytecode_cache = NodeCache::new(64, "bytecode-test-graph");
    let mut bytecode = BytecodeEvaluator::new(&program, &bytecode_cache, &kernel);
    let bytecode_value = bytecode.eval(root).expect("bytecode eval");

    let (Value::Solid(graph_solid), Value::Solid(bytecode_solid)) = (graph_value, bytecode_value)
    else {
        panic!("expected solid results");
    };
    assert!(
        (kernel.solid_volume(&graph_solid) - kernel.solid_volume(&bytecode_solid)).abs() < 1e-9
    );
    assert_eq!(graph.evaluated_nodes, bytecode.evaluated_nodes);
    assert_eq!(graph.cache_hits, bytecode.cache_hits);
    assert_eq!(graph.cache_misses, bytecode.cache_misses);
}

#[test]
fn recursive_functions_match_graph_and_bytecode() {
    let program = compile(
        "\
(defun fact (n)
  (if (<= n 1) 1 (* n (fact (- n 1)))))
(part \"fact\"
  (box [(fact 5) 1 1]))",
    );
    let kernel = ManifoldKernel;
    let root = program.root.expect("root");
    let graph_cache = NodeCache::new(64, "function-test-graph");
    let mut graph = GraphEvaluator::new(&program, &graph_cache, &kernel);
    let graph_value = graph.eval(root).expect("graph eval");
    let bytecode_cache = NodeCache::new(64, "function-test-bytecode");
    let mut bytecode = BytecodeEvaluator::new(&program, &bytecode_cache, &kernel);
    let bytecode_value = bytecode.eval(root).expect("bytecode eval");

    let (Value::Solid(graph_solid), Value::Solid(bytecode_solid)) = (graph_value, bytecode_value)
    else {
        panic!("expected solid results");
    };
    assert!(
        (kernel.solid_volume(&graph_solid) - kernel.solid_volume(&bytecode_solid)).abs() < 1e-9
    );
    assert!((kernel.solid_volume(&graph_solid) - 120.0).abs() < 1e-9);
}

#[test]
fn closures_match_graph_and_bytecode() {
    let program = compile(
        "\
(defun make-adder (x) (lambda (y) (+ x y)))
(part \"closure\"
  (define add5 (make-adder 5))
  (box [(add5 7) 1 1]))",
    );
    let kernel = ManifoldKernel;
    let root = program.root.expect("root");
    let graph_cache = NodeCache::new(64, "closure-test-graph");
    let mut graph = GraphEvaluator::new(&program, &graph_cache, &kernel);
    let graph_value = graph.eval(root).expect("graph eval");
    let bytecode_cache = NodeCache::new(64, "closure-test-bytecode");
    let mut bytecode = BytecodeEvaluator::new(&program, &bytecode_cache, &kernel);
    let bytecode_value = bytecode.eval(root).expect("bytecode eval");

    let (Value::Solid(graph_solid), Value::Solid(bytecode_solid)) = (graph_value, bytecode_value)
    else {
        panic!("expected solid results");
    };
    assert!(
        (kernel.solid_volume(&graph_solid) - kernel.solid_volume(&bytecode_solid)).abs() < 1e-9
    );
    assert!((kernel.solid_volume(&graph_solid) - 12.0).abs() < 1e-9);
}
