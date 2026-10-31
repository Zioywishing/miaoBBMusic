//! Owned PCM buffers and group-local processing. Fan-out shares; mutation copies only on conflict.
use crate::graph::{self, Edge, GraphError, Node, Plan};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    slot: usize,
    generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub buffer: Buffer,
    pub epoch: u64,
    pub start_frame: i64,
    pub sample_rate: u32,
    pub channels: u32,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    PoolFull,
    StaleBuffer,
    SharedBuffer,
    InvalidFormat,
    Occupied,
    InvalidNode,
    Graph(GraphError),
    Node(String),
}
struct Slot {
    data: Vec<f32>,
    generation: u64,
    readers: usize,
}
pub struct BufferPool {
    slots: Vec<Slot>,
    free: Vec<usize>,
    max_samples: usize,
}
impl BufferPool {
    pub fn new(blocks: usize, max_samples: usize) -> Self {
        Self {
            slots: (0..blocks)
                .map(|_| Slot {
                    data: Vec::with_capacity(max_samples),
                    generation: 0,
                    readers: 0,
                })
                .collect(),
            free: (0..blocks).rev().collect(),
            max_samples,
        }
    }
    pub fn copy_from(&mut self, samples: &[f32]) -> Result<Buffer, Error> {
        if samples.len() > self.max_samples {
            return Err(Error::InvalidFormat);
        }
        let slot = self.free.pop().ok_or(Error::PoolFull)?;
        let value = &mut self.slots[slot];
        value.generation = value.generation.wrapping_add(1);
        value.readers = 1;
        value.data.clear();
        value.data.extend_from_slice(samples);
        Ok(Buffer {
            slot,
            generation: value.generation,
        })
    }
    fn slot(&self, id: Buffer) -> Result<&Slot, Error> {
        self.slots
            .get(id.slot)
            .filter(|s| s.generation == id.generation && s.readers > 0)
            .ok_or(Error::StaleBuffer)
    }
    pub fn samples(&self, id: Buffer) -> Result<&[f32], Error> {
        Ok(&self.slot(id)?.data)
    }
    pub fn samples_mut(&mut self, id: Buffer) -> Result<&mut [f32], Error> {
        if self.slot(id)?.readers != 1 {
            return Err(Error::SharedBuffer);
        }
        Ok(&mut self.slots[id.slot].data)
    }
    pub fn retain(&mut self, id: Buffer) -> Result<Buffer, Error> {
        self.slot(id)?;
        self.slots[id.slot].readers += 1;
        Ok(id)
    }
    pub fn release(&mut self, id: Buffer) -> Result<(), Error> {
        self.slot(id)?;
        let slot = &mut self.slots[id.slot];
        slot.readers -= 1;
        if slot.readers == 0 {
            self.free.push(id.slot);
        }
        Ok(())
    }
    pub fn make_unique(&mut self, id: Buffer) -> Result<Buffer, Error> {
        if self.slot(id)?.readers == 1 {
            return Ok(id);
        }
        let slot = self.free.pop().ok_or(Error::PoolFull)?;
        let (source, target) = if id.slot < slot {
            let (a, b) = self.slots.split_at_mut(slot);
            (&a[id.slot], &mut b[0])
        } else {
            let (a, b) = self.slots.split_at_mut(id.slot);
            (&b[0], &mut a[slot])
        };
        target.data.clear();
        target.data.extend_from_slice(&source.data);
        target.generation = target.generation.wrapping_add(1);
        target.readers = 1;
        let result = Buffer {
            slot,
            generation: target.generation,
        };
        self.release(id)?;
        Ok(result)
    }
    pub fn add(&mut self, destination: Buffer, source: Buffer, gain: f32) -> Result<(), Error> {
        if self.slot(destination)?.readers != 1 || destination.slot == source.slot {
            return Err(Error::SharedBuffer);
        }
        if self.slot(destination)?.data.len() != self.slot(source)?.data.len() {
            return Err(Error::InvalidFormat);
        }
        let (dst, src) = if destination.slot < source.slot {
            let (a, b) = self.slots.split_at_mut(source.slot);
            (&mut a[destination.slot].data, &b[0].data)
        } else {
            let (a, b) = self.slots.split_at_mut(destination.slot);
            (&mut b[0].data, &a[source.slot].data)
        };
        for (out, input) in dst.iter_mut().zip(src) {
            *out += input * gain;
        }
        Ok(())
    }
    pub fn in_use(&self) -> usize {
        self.slots.len() - self.free.len()
    }
}

pub enum Step {
    Ready,
    Pending,
}
pub trait Processor {
    /// Ready consumes inputs. Pending retains inputs or owns them internally until wake/reset.
    fn process(
        &mut self,
        pool: &mut BufferPool,
        inputs: &mut [Option<Block>],
        outputs: &mut [Option<Block>],
    ) -> Result<Step, Error>;
    fn reset(&mut self, _pool: &mut BufferPool, _epoch: u64) -> Result<(), Error> {
        Ok(())
    }
}
struct Instance {
    processor: Option<Box<dyn Processor>>,
    inputs: Vec<Option<Block>>,
    outputs: Vec<Option<Block>>,
    waiting: bool,
    poll: bool,
}

/// A general DAG scheduler uses single-slot backpressure only where graph branches/asynchrony
/// require it. Pure unary chains can use `Chain` below without queues or wakeups.
pub struct Runtime {
    plan: Plan,
    instances: Vec<Instance>,
    routes: Vec<Vec<Vec<graph::Port>>>,
    sinks: Vec<usize>,
    ready: VecDeque<usize>,
    scheduled: Vec<bool>,
    epoch: u64,
}
impl Runtime {
    pub fn new(
        nodes: Vec<Node>,
        edges: Vec<Edge>,
        sinks: Vec<usize>,
        processors: Vec<Option<Box<dyn Processor>>>,
    ) -> Result<Self, Error> {
        let plan = graph::compile(&nodes, &edges, &sinks).map_err(Error::Graph)?;
        if processors.len() != nodes.len() {
            return Err(Error::InvalidNode);
        }
        let mut routes: Vec<Vec<Vec<graph::Port>>> = nodes
            .iter()
            .map(|n| vec![Vec::new(); n.outputs.len()])
            .collect();
        for e in edges {
            routes[e.from.node][e.from.index].push(e.to);
        }
        let instances = nodes
            .iter()
            .zip(processors)
            .map(|(n, processor)| Instance {
                processor,
                inputs: vec![None; n.inputs.len()],
                outputs: vec![None; n.outputs.len()],
                waiting: false,
                poll: false,
            })
            .collect();
        let count = nodes.len();
        Ok(Self {
            plan,
            instances,
            routes,
            sinks,
            ready: VecDeque::with_capacity(count),
            scheduled: vec![false; count],
            epoch: 0,
        })
    }
    fn schedule(&mut self, node: usize) {
        if !self.scheduled[node] {
            self.scheduled[node] = true;
            self.ready.push_back(node);
        }
    }
    /// On success owns block; on error caller still owns it.
    pub fn push(&mut self, source: usize, port: usize, block: Block) -> Result<(), Error> {
        if block.epoch != self.epoch {
            return Err(Error::StaleBuffer);
        }
        let instance = self.instances.get_mut(source).ok_or(Error::InvalidNode)?;
        if !instance.inputs.is_empty() {
            return Err(Error::InvalidNode);
        }
        let output = instance.outputs.get_mut(port).ok_or(Error::InvalidNode)?;
        if output.is_some() {
            return Err(Error::Occupied);
        }
        *output = Some(block);
        self.schedule(source);
        Ok(())
    }
    pub fn wake(&mut self, node: usize) -> Result<(), Error> {
        let value = self.instances.get_mut(node).ok_or(Error::InvalidNode)?;
        if value.waiting {
            value.poll = true;
            value.waiting = false;
            self.schedule(node);
        }
        Ok(())
    }
    pub fn run_ready(&mut self, pool: &mut BufferPool) -> Result<(), Error> {
        while let Some(id) = self.ready.pop_front() {
            self.scheduled[id] = false;
            if !self.flush(id, pool)? {
                continue;
            }
            if self.sinks.contains(&id) {
                continue;
            }
            let record = &mut self.instances[id];
            if record.waiting
                || (!record.poll
                    && (record.inputs.is_empty() || record.inputs.iter().any(Option::is_none)))
            {
                continue;
            }
            let Some(processor) = record.processor.as_mut() else {
                return Err(Error::InvalidNode);
            };
            record.poll = false;
            match processor.process(pool, &mut record.inputs, &mut record.outputs)? {
                Step::Ready => {
                    for input in &mut record.inputs {
                        if let Some(block) = input.take() {
                            pool.release(block.buffer)?;
                        }
                    }
                    self.schedule(id);
                    for i in 0..self.plan.predecessors[id].len() {
                        self.schedule(self.plan.predecessors[id][i]);
                    }
                }
                Step::Pending => record.waiting = true,
            }
        }
        Ok(())
    }
    fn flush(&mut self, id: usize, pool: &mut BufferPool) -> Result<bool, Error> {
        for port in 0..self.instances[id].outputs.len() {
            if self.instances[id].outputs[port].is_none() {
                continue;
            }
            let route = &self.routes[id][port];
            if route.iter().any(|p| {
                self.plan.required[p.node] && self.instances[p.node].inputs[p.index].is_some()
            }) {
                return Ok(false);
            }
            let block = self.instances[id].outputs[port].take().unwrap();
            for i in 0..self.routes[id][port].len() {
                let target = self.routes[id][port][i];
                if self.instances[target.node].inputs[target.index].is_none() {
                    pool.retain(block.buffer)?;
                    self.instances[target.node].inputs[target.index] = Some(block);
                    self.schedule(target.node);
                }
                // Non-required busy analysis branches drop their copy, never stall the sink.
            }
            pool.release(block.buffer)?;
        }
        Ok(true)
    }
    pub fn take_sink(&mut self, sink: usize, port: usize) -> Result<Option<Block>, Error> {
        if !self.sinks.contains(&sink) {
            return Err(Error::InvalidNode);
        }
        let block = self.instances[sink]
            .inputs
            .get_mut(port)
            .ok_or(Error::InvalidNode)?
            .take();
        for i in 0..self.plan.predecessors[sink].len() {
            self.schedule(self.plan.predecessors[sink][i]);
        }
        Ok(block)
    }
    pub fn reset(&mut self, pool: &mut BufferPool, epoch: u64) -> Result<(), Error> {
        for instance in &mut self.instances {
            if let Some(processor) = instance.processor.as_mut() {
                processor.reset(pool, epoch)?;
            }
            for block in instance
                .inputs
                .iter_mut()
                .chain(instance.outputs.iter_mut())
            {
                if let Some(block) = block.take() {
                    pool.release(block.buffer)?;
                }
            }
            instance.waiting = false;
            instance.poll = false;
        }
        self.ready.clear();
        self.scheduled.fill(false);
        self.epoch = epoch;
        Ok(())
    }
}

pub trait InPlace {
    fn process(&mut self, pcm: &mut [f32], block: &Block) -> Result<(), Error>;
    fn reset(&mut self, epoch: u64) -> Result<(), Error>;
}
pub struct Chain {
    nodes: Vec<Box<dyn InPlace>>,
}
impl Chain {
    pub fn new(nodes: Vec<Box<dyn InPlace>>) -> Self {
        Self { nodes }
    }
    pub fn process(&mut self, pool: &mut BufferPool, mut block: Block) -> Result<Block, Error> {
        block.buffer = match pool.make_unique(block.buffer) {
            Ok(value) => value,
            Err(error) => {
                pool.release(block.buffer)?;
                return Err(error);
            }
        };
        for node in &mut self.nodes {
            if let Err(error) = node.process(pool.samples_mut(block.buffer)?, &block) {
                pool.release(block.buffer)?;
                return Err(error);
            }
        }
        Ok(block)
    }
    pub fn reset(&mut self, epoch: u64) -> Result<(), Error> {
        for node in &mut self.nodes {
            node.reset(epoch)?;
        }
        Ok(())
    }
}
