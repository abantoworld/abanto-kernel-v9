// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)
// Environment: #![no_std], zero unsafe, zero alloc

//! Universal CPU and NUMA platform topology descriptor validation.
//!
//! Designed to represent SMP desktops/laptops, multi-socket NUMA servers,
//! heterogeneous big.LITTLE mobile SoCs, real-time embedded nodes, and
//! single-core IoT devices inside one shared kernel core.

/// Functional class of a logical CPU execution context.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuClass {
    /// Homogeneous / general-purpose CPU core.
    Standard = 0,
    /// High-throughput performance core (heterogeneous SMP).
    Performance = 1,
    /// Energy-efficiency core (heterogeneous SMP / mobile).
    Efficiency = 2,
    /// Deterministic low-latency / real-time core (embedded / industrial).
    Realtime = 3,
}

/// Architecture-neutral description of one logical CPU discovered at boot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuNodeDescriptor {
    /// Zero-based kernel-assigned logical CPU identifier.
    pub logical_id: u32,
    /// Hardware affinity ID (e.g., APIC ID, MPIDR Aff, RISC-V hartid).
    pub hw_id: u64,
    /// NUMA memory locality domain (0 for UMA / single-socket platforms).
    pub numa_domain: u16,
    /// Physical package / socket identifier.
    pub socket_id: u16,
    /// Heterogeneous scheduling class hint.
    pub class: CpuClass,
    /// True for the primary boot strap processor (BSP / boot hart).
    pub is_boot_cpu: bool,
}

/// Errors reported when validating a platform CPU topology description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopologyError {
    /// Topology slice contained zero CPUs.
    EmptyTopology,
    /// Exactly one boot CPU must be marked with `is_boot_cpu = true`.
    InvalidBootCpuCount,
    /// Two descriptors shared the same `logical_id`.
    DuplicateLogicalId,
    /// Two descriptors shared the same hardware identifier (`hw_id`).
    DuplicateHardwareId,
}

/// Aggregated topology summary consumed by future scheduler/allocator phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TopologySummary {
    /// Total logical CPUs validated.
    pub total_cpus: usize,
    /// Number of [`CpuClass::Standard`] CPUs.
    pub standard_cpus: usize,
    /// Number of [`CpuClass::Performance`] CPUs.
    pub performance_cpus: usize,
    /// Number of [`CpuClass::Efficiency`] CPUs.
    pub efficiency_cpus: usize,
    /// Number of [`CpuClass::Realtime`] CPUs.
    pub realtime_cpus: usize,
    /// Distinct NUMA domain count.
    pub numa_domains: usize,
    /// Distinct socket count.
    pub sockets: usize,
}

/// Validates CPU topology invariants without dynamic allocation.
pub fn validate_topology(nodes: &[CpuNodeDescriptor]) -> Result<TopologySummary, TopologyError> {
    if nodes.is_empty() {
        return Err(TopologyError::EmptyTopology);
    }

    let mut boot_count = 0usize;
    let mut summary = TopologySummary {
        total_cpus: nodes.len(),
        ..TopologySummary::default()
    };

    let mut i = 0usize;
    while i < nodes.len() {
        let n = nodes[i];
        if n.is_boot_cpu {
            boot_count += 1;
        }
        let mut j = i + 1;
        while j < nodes.len() {
            if nodes[j].logical_id == n.logical_id {
                return Err(TopologyError::DuplicateLogicalId);
            }
            if nodes[j].hw_id == n.hw_id {
                return Err(TopologyError::DuplicateHardwareId);
            }
            j += 1;
        }

        let mut seen_numa = false;
        let mut seen_socket = false;
        let mut k = 0usize;
        while k < i {
            if nodes[k].numa_domain == n.numa_domain {
                seen_numa = true;
            }
            if nodes[k].socket_id == n.socket_id {
                seen_socket = true;
            }
            k += 1;
        }
        if !seen_numa {
            summary.numa_domains += 1;
        }
        if !seen_socket {
            summary.sockets += 1;
        }

        match n.class {
            CpuClass::Standard => summary.standard_cpus += 1,
            CpuClass::Performance => summary.performance_cpus += 1,
            CpuClass::Efficiency => summary.efficiency_cpus += 1,
            CpuClass::Realtime => summary.realtime_cpus += 1,
        }
        i += 1;
    }

    if boot_count != 1 {
        return Err(TopologyError::InvalidBootCpuCount);
    }

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu(
        logical_id: u32,
        hw_id: u64,
        numa_domain: u16,
        socket_id: u16,
        class: CpuClass,
        is_boot_cpu: bool,
    ) -> CpuNodeDescriptor {
        CpuNodeDescriptor {
            logical_id,
            hw_id,
            numa_domain,
            socket_id,
            class,
            is_boot_cpu,
        }
    }

    #[test]
    fn validates_heterogeneous_multi_numa_topology() {
        let nodes = [
            cpu(0, 0x000, 0, 0, CpuClass::Performance, true),
            cpu(1, 0x001, 0, 0, CpuClass::Efficiency, false),
            cpu(2, 0x100, 1, 1, CpuClass::Performance, false),
            cpu(3, 0x101, 1, 1, CpuClass::Realtime, false),
        ];
        let s = validate_topology(&nodes).expect("valid topology");
        assert_eq!(s.total_cpus, 4);
        assert_eq!(s.performance_cpus, 2);
        assert_eq!(s.efficiency_cpus, 1);
        assert_eq!(s.realtime_cpus, 1);
        assert_eq!(s.numa_domains, 2);
        assert_eq!(s.sockets, 2);
    }

    #[test]
    fn rejects_invalid_topology_cases() {
        assert_eq!(validate_topology(&[]), Err(TopologyError::EmptyTopology));
        assert_eq!(
            validate_topology(&[cpu(0, 0, 0, 0, CpuClass::Standard, false)]),
            Err(TopologyError::InvalidBootCpuCount)
        );
        assert_eq!(
            validate_topology(&[
                cpu(0, 0, 0, 0, CpuClass::Standard, true),
                cpu(0, 1, 0, 0, CpuClass::Standard, false),
            ]),
            Err(TopologyError::DuplicateLogicalId)
        );
        assert_eq!(
            validate_topology(&[
                cpu(0, 7, 0, 0, CpuClass::Standard, true),
                cpu(1, 7, 0, 0, CpuClass::Standard, false),
            ]),
            Err(TopologyError::DuplicateHardwareId)
        );
    }
}
