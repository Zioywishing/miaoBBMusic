use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Audio,
    Video,
    Metadata,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port {
    pub node: usize,
    pub index: usize,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub inputs: Vec<MediaKind>,
    pub outputs: Vec<MediaKind>,
}

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub from: Port,
    pub to: Port,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GraphError {
    MissingNode,
    MissingPort,
    TypeMismatch,
    MultipleProducers,
    UnconnectedInput,
    Cycle,
    MissingSink,
}

/// Compiled once per structural change. Runtime readiness uses these adjacency lists.
#[derive(Debug)]
pub struct Plan {
    pub order: Vec<usize>,
    pub successors: Vec<Vec<usize>>,
    pub predecessors: Vec<Vec<usize>>,
    pub required: Vec<bool>,
}

pub fn compile(nodes: &[Node], edges: &[Edge], sinks: &[usize]) -> Result<Plan, GraphError> {
    if sinks.is_empty() || sinks.iter().any(|&i| i >= nodes.len()) {
        return Err(GraphError::MissingSink);
    }
    let mut incoming = HashSet::new();
    let mut successors = vec![Vec::new(); nodes.len()];
    let mut predecessors = vec![Vec::new(); nodes.len()];
    for edge in edges {
        let a = nodes.get(edge.from.node).ok_or(GraphError::MissingNode)?;
        let b = nodes.get(edge.to.node).ok_or(GraphError::MissingNode)?;
        let output = a
            .outputs
            .get(edge.from.index)
            .ok_or(GraphError::MissingPort)?;
        let input = b.inputs.get(edge.to.index).ok_or(GraphError::MissingPort)?;
        if input != output {
            return Err(GraphError::TypeMismatch);
        }
        if !incoming.insert((edge.to.node, edge.to.index)) {
            return Err(GraphError::MultipleProducers);
        }
        successors[edge.from.node].push(edge.to.node);
        predecessors[edge.to.node].push(edge.from.node);
    }
    for (id, node) in nodes.iter().enumerate() {
        if (0..node.inputs.len()).any(|i| !incoming.contains(&(id, i))) {
            return Err(GraphError::UnconnectedInput);
        }
    }
    let mut degree: Vec<_> = predecessors.iter().map(Vec::len).collect();
    let mut ready: VecDeque<_> = degree
        .iter()
        .enumerate()
        .filter_map(|(i, &n)| (n == 0).then_some(i))
        .collect();
    let mut order = Vec::with_capacity(nodes.len());
    while let Some(id) = ready.pop_front() {
        order.push(id);
        for &next in &successors[id] {
            degree[next] -= 1;
            if degree[next] == 0 {
                ready.push_back(next);
            }
        }
    }
    if order.len() != nodes.len() {
        return Err(GraphError::Cycle);
    }
    let mut required = vec![false; nodes.len()];
    let mut stack = sinks.to_vec();
    while let Some(id) = stack.pop() {
        if !required[id] {
            required[id] = true;
            stack.extend(&predecessors[id]);
        }
    }
    Ok(Plan {
        order,
        successors,
        predecessors,
        required,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn edge(a: usize, b: usize, input: usize) -> Edge {
        Edge {
            from: Port { node: a, index: 0 },
            to: Port {
                node: b,
                index: input,
            },
        }
    }
    #[test]
    fn branch_and_join_compile_without_marking_optional_analysis_required() {
        let nodes = vec![
            Node {
                inputs: vec![],
                outputs: vec![MediaKind::Audio],
            },
            Node {
                inputs: vec![MediaKind::Audio],
                outputs: vec![MediaKind::Audio],
            },
            Node {
                inputs: vec![MediaKind::Audio],
                outputs: vec![MediaKind::Audio],
            },
            Node {
                inputs: vec![MediaKind::Audio, MediaKind::Audio],
                outputs: vec![],
            },
            Node {
                inputs: vec![MediaKind::Audio],
                outputs: vec![MediaKind::Metadata],
            },
        ];
        let plan = compile(
            &nodes,
            &[
                edge(0, 1, 0),
                edge(0, 2, 0),
                edge(1, 3, 0),
                edge(2, 3, 1),
                edge(0, 4, 0),
            ],
            &[3],
        )
        .unwrap();
        assert_eq!(plan.required, [true, true, true, true, false]);
        assert!(plan.order.iter().position(|&x| x == 1) < plan.order.iter().position(|&x| x == 3));
    }
    #[test]
    fn rejects_cycles_and_implicit_mix() {
        let nodes = vec![
            Node {
                inputs: vec![MediaKind::Audio],
                outputs: vec![MediaKind::Audio]
            };
            2
        ];
        assert_eq!(
            compile(&nodes, &[edge(0, 1, 0), edge(1, 0, 0)], &[1]).unwrap_err(),
            GraphError::Cycle
        );
        assert_eq!(
            compile(&nodes, &[edge(0, 1, 0), edge(1, 1, 0)], &[1]).unwrap_err(),
            GraphError::MultipleProducers
        );
    }
}
