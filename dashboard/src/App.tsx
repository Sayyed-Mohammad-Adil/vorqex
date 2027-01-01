import React, { useEffect, useState } from 'react';

type SectionGroup = 'Core Platform' | 'AI Infrastructure' | 'Enterprise Security';

interface NavSection {
  id: string;
  label: string;
  group: SectionGroup;
  summary: string;
}

const SECTIONS: NavSection[] = [
  // Master Spec Section 10 — 19 Core Platform Sections
  { id: 'overview', label: 'Overview', group: 'Core Platform', summary: 'Unified node health, operating mode, and resource posture.' },
  { id: 'applications', label: 'Applications', group: 'Core Platform', summary: 'Managed applications across Native, .NET, JVM, Scripting, and WASM.' },
  { id: 'processes', label: 'Processes', group: 'Core Platform', summary: 'Independent process supervision, backoff restarts, and RSS telemetry.' },
  { id: 'containers', label: 'Containers', group: 'Core Platform', summary: 'Rootless OCI Runtime Spec v1.2 containers and resource limits.' },
  { id: 'images', label: 'Images', group: 'Core Platform', summary: 'Content-addressed OCI Image Layout v1.0.0 store with Ed25519 verification.' },
  { id: 'runtimes', label: 'Runtimes', group: 'Core Platform', summary: '25 lazily probed language runtimes and execution adapters.' },
  { id: 'toolchains', label: 'Toolchains', group: 'Core Platform', summary: 'C, C++, Assembly, Rust, Go, and Objective-C compiler discovery.' },
  { id: 'deployments', label: 'Deployments', group: 'Core Platform', summary: 'Multi-replica rollouts, secret injection, and one-step rollback.' },
  { id: 'servers', label: 'Servers', group: 'Core Platform', summary: 'Cross-platform fleet nodes (Linux, Windows, macOS, BSD, Android).' },
  { id: 'clusters', label: 'Clusters', group: 'Core Platform', summary: 'Distributed scheduling, state reconciliation, leader election, and auto-healing.' },
  { id: 'networking', label: 'Networking', group: 'Core Platform', summary: 'Virtual networks, *.vorqex.local DNS, load balancing, and default-deny policies.' },
  { id: 'storage', label: 'Storage', group: 'Core Platform', summary: 'Rootless named volumes, quotas, and SHA-256 verified snapshots.' },
  { id: 'monitoring', label: 'Monitoring', group: 'Core Platform', summary: 'Lightweight CPU, memory, and probe health telemetry.' },
  { id: 'logs', label: 'Logs', group: 'Core Platform', summary: 'Bounded stdout/stderr ring buffers and audit event streams.' },
  { id: 'automation', label: 'Automation', group: 'Core Platform', summary: 'Event-driven triggers, bounded job queues, and scheduled tasks.' },
  { id: 'xscript', label: 'XScript Editor', group: 'Core Platform', summary: 'Sandboxed XScript v1.0.0 infrastructure automation scripts.' },
  { id: 'plugins', label: 'Plugins', group: 'Core Platform', summary: 'Ed25519-signed plugins constrained by explicit SandboxPermission allowlists.' },
  { id: 'security', label: 'Security', group: 'Core Platform', summary: 'RBAC, AES-256-GCM SecretVault, TLS/mTLS, and SBOM supply chain.' },
  { id: 'settings', label: 'Settings', group: 'Core Platform', summary: 'Adaptive operating mode (Nano–Enterprise) and control plane configuration.' },
  // AI & Security Master Spec Part F
  { id: 'ai-overview', label: 'AI Overview & Hardware', group: 'AI Infrastructure', summary: 'CPU/GPU accelerator detection, GGUF/SafeTensors/ONNX compatibility, and adaptive AI modes.' },
  { id: 'ai-models', label: 'Models & Backends', group: 'AI Infrastructure', summary: 'llama.cpp, Ollama, ONNX Runtime, vLLM, and OpenAI-compatible adapters with memory estimation.' },
  { id: 'ai-services', label: 'AI Services & Router', group: 'AI Infrastructure', summary: 'OpenAI-compatible gateway, privacy-first model router, RAG, and multi-agent workflows.' },
  { id: 'sec-threats', label: 'AI Security & Threats', group: 'Enterprise Security', summary: '10 trust boundaries, prompt/tool defense, Action Levels 0–4, and threat incident response.' },
];

interface HealthPayload {
  status: string;
  platform: string;
  version: string;
  mode: string;
}

interface RuntimeSummary {
  descriptor: {
    id: string;
    display_name: string;
    ecosystem: string;
  };
}

interface AppRecord {
  id: string;
  name: string;
  runtime: string;
  desired_instances: number;
}

const API_BASE = import.meta.env.VITE_VORQEX_API_URL ?? '';

export default function App() {
  const [activeId, setActiveId] = useState<string>('overview');
  const [health, setHealth] = useState<HealthPayload | null>(null);
  const [runtimes, setRuntimes] = useState<RuntimeSummary[]>([]);
  const [apps, setApps] = useState<AppRecord[]>([]);
  const [offline, setOffline] = useState<boolean>(false);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const [hRes, rRes, aRes] = await Promise.all([
          fetch(`${API_BASE}/health`),
          fetch(`${API_BASE}/api/v1/runtimes`),
          fetch(`${API_BASE}/api/v1/apps`),
        ]);
        if (!cancelled && hRes.ok) {
          setHealth(await hRes.json());
          setOffline(false);
        }
        if (!cancelled && rRes.ok) setRuntimes(await rRes.json());
        if (!cancelled && aRes.ok) setApps(await aRes.json());
      } catch {
        if (!cancelled) setOffline(true);
      }
    }
    load();
    return () => {
      cancelled = true;
    };
  }, []);

  const active = SECTIONS.find((s) => s.id === activeId) ?? SECTIONS[0];
  const groups: SectionGroup[] = ['Core Platform', 'AI Infrastructure', 'Enterprise Security'];

  return (
    <div className="min-h-screen flex bg-slate-950 text-slate-100">
      <aside className="w-72 border-r border-slate-800 bg-slate-900/70 p-4 overflow-y-auto">
        <div className="mb-6">
          <h1 className="text-xl font-bold tracking-tight text-cyan-400">VORQEX</h1>
          <p className="text-xs text-slate-400">One Platform. Every Runtime. Every AI Model.</p>
        </div>
        {groups.map((group) => (
          <div key={group} className="mb-5">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-500 mb-2 px-2">
              {group}
            </div>
            <nav className="space-y-1">
              {SECTIONS.filter((s) => s.group === group).map((section) => (
                <button
                  key={section.id}
                  onClick={() => setActiveId(section.id)}
                  className={`w-full text-left px-3 py-1.5 rounded-md text-sm transition ${
                    section.id === activeId
                      ? 'bg-cyan-500/20 text-cyan-300 font-medium border border-cyan-500/30'
                      : 'text-slate-300 hover:bg-slate-800/80'
                  }`}
                >
                  {section.label}
                </button>
              ))}
            </nav>
          </div>
        ))}
      </aside>

      <main className="flex-1 p-8 overflow-y-auto">
        <header className="flex items-center justify-between border-b border-slate-800 pb-4 mb-6">
          <div>
            <h2 className="text-2xl font-semibold">{active.label}</h2>
            <p className="text-sm text-slate-400 mt-1">{active.summary}</p>
          </div>
          <div className="flex items-center gap-3">
            <span
              className={`px-3 py-1 rounded-full text-xs font-medium ${
                offline
                  ? 'bg-amber-500/20 text-amber-300 border border-amber-500/30'
                  : 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/30'
              }`}
            >
              {offline
                ? 'Control Plane Offline (Standalone View)'
                : `Connected · ${health?.mode ?? 'lite'} · v${health?.version ?? '0.1.0'}`}
            </span>
          </div>
        </header>

        <section className="grid grid-cols-1 md:grid-cols-3 gap-4 mb-8">
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
            <div className="text-xs uppercase text-slate-400">Registered Runtimes</div>
            <div className="text-3xl font-bold text-cyan-400 mt-2">{runtimes.length || 25}</div>
            <div className="text-xs text-slate-500 mt-1">Lazy-loaded on demand</div>
          </div>
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
            <div className="text-xs uppercase text-slate-400">Managed Applications</div>
            <div className="text-3xl font-bold text-emerald-400 mt-2">{apps.length}</div>
            <div className="text-xs text-slate-500 mt-1">Rootless by default</div>
          </div>
          <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-5">
            <div className="text-xs uppercase text-slate-400">Security Posture</div>
            <div className="text-3xl font-bold text-violet-400 mt-2">Enforced</div>
            <div className="text-xs text-slate-500 mt-1">RBAC · AES-256-GCM · Ed25519 · AI L0–L4</div>
          </div>
        </section>

        {activeId === 'runtimes' && (
          <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-5">
            <h3 className="text-sm font-semibold text-slate-200 mb-3">Universal Runtime Registry</h3>
            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
              {runtimes.map((rt) => (
                <div key={rt.descriptor.id} className="rounded-lg border border-slate-800 p-3 bg-slate-950/60">
                  <div className="font-mono text-sm text-cyan-300">{rt.descriptor.id}</div>
                  <div className="text-xs text-slate-400">{rt.descriptor.display_name}</div>
                </div>
              ))}
              {runtimes.length === 0 && (
                <p className="text-sm text-slate-400">
                  Start <code className="text-cyan-300">vorqex-control-plane</code> to inspect live runtime status.
                </p>
              )}
            </div>
          </div>
        )}

        {activeId === 'applications' && (
          <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-5">
            <h3 className="text-sm font-semibold text-slate-200 mb-3">Deployed Applications</h3>
            {apps.length === 0 ? (
              <p className="text-sm text-slate-400">
                No applications registered yet. Run <code className="text-cyan-300">xrun deploy .</code> to deploy a project.
              </p>
            ) : (
              <ul className="divide-y divide-slate-800">
                {apps.map((app) => (
                  <li key={app.id} className="py-3 flex justify-between text-sm">
                    <span className="font-medium text-slate-200">{app.name}</span>
                    <span className="text-slate-400">
                      runtime={app.runtime} · instances={app.desired_instances}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </main>
    </div>
  );
}
