import { useCallback, useEffect, useState } from "react";
import { Navigate } from "react-router";
import { useAuth } from "../context/AuthContext";
import { DEFAULT_LOCALE, getDictionary } from "../i18n";
import {
  approveAdminOrganization,
  closeAdminOrganization,
  listAdminAuditEvents,
  listAdminOrganizations,
  listAdminUsers,
  reactivateAdminUser,
  reinstateAdminOrganization,
  rejectAdminOrganization,
  suspendAdminOrganization,
  suspendAdminUser
} from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { AdminUserItem, AuditEventItem, OrganizationItem } from "../types/api";

type AdminTab = "organizations" | "users" | "audit";

export function AdminPortalPage() {
  const t = getDictionary(DEFAULT_LOCALE);
  const { user, loading } = useAuth();
  const [tab, setTab] = useState<AdminTab>("organizations");
  const [statusFilter, setStatusFilter] = useState("");
  const [orgs, setOrgs] = useState<OrganizationItem[]>([]);
  const [users, setUsers] = useState<AdminUserItem[]>([]);
  const [auditEvents, setAuditEvents] = useState<AuditEventItem[]>([]);
  const [rejectReasons, setRejectReasons] = useState<Record<string, string>>({});
  const [feedback, setFeedback] = useState<{ type: "ok" | "err"; text: string } | null>(null);

  const canGovern =
    user?.platform_membership?.status === "active" &&
    (user.platform_membership.role === "super_admin" || user.platform_membership.role === "operations_admin");

  const loadData = useCallback(async () => {
    try {
      const [orgList, userList, auditList] = await Promise.all([
        listAdminOrganizations(statusFilter),
        listAdminUsers(),
        listAdminAuditEvents()
      ]);
      setOrgs(orgList);
      setUsers(userList);
      setAuditEvents(auditList);
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.message : "Error cargando panel." });
    }
  }, [statusFilter]);

  useEffect(() => {
    if (user?.account_type === "platform_staff") {
      void loadData();
    }
  }, [user, loadData]);

  if (loading) return <p className="text-sm text-slate-500">Cargando portal administrativo...</p>;
  if (!user) return <Navigate to="/ingresar?tipo=platform_staff" replace />;
  if (user.account_type !== "platform_staff") {
    return (
      <div className="rounded-xl border border-rose-200 bg-rose-50 p-6 text-sm text-rose-900">
        Acceso restringido a administradores autorizados de la plataforma.
      </div>
    );
  }

  async function runAction(fn: () => Promise<unknown>, okMsg: string) {
    setFeedback(null);
    try {
      await fn();
      await loadData();
      setFeedback({ type: "ok", text: okMsg });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.message : "Acción rechazada." });
    }
  }

  return (
    <div className="space-y-6">
      <header>
        <h1 className="text-2xl font-semibold text-slate-900">Portal Administrativo</h1>
        <p className="text-sm text-slate-600">
          Rol administrativo: <strong>{user.platform_membership?.role ?? "sin membresía"}</strong>. Todas las acciones
          sensibles quedan registradas en auditoría.
        </p>
      </header>

      {feedback && (
        <div
          role={feedback.type === "err" ? "alert" : "status"}
          className={`rounded-lg border p-3 text-sm ${
            feedback.type === "ok"
              ? "border-emerald-200 bg-emerald-50 text-emerald-900"
              : "border-rose-200 bg-rose-50 text-rose-800"
          }`}
        >
          {feedback.text}
        </div>
      )}

      <div className="flex flex-wrap gap-2 border-b border-slate-200 pb-2">
        {(
          [
            ["organizations", `Organizaciones (${orgs.length})`],
            ["users", `Usuarios (${users.length})`],
            ["audit", `Auditoría (${auditEvents.length})`]
          ] as [AdminTab, string][]
        ).map(([key, label]) => (
          <button
            key={key}
            type="button"
            onClick={() => setTab(key)}
            className={`rounded-lg px-3 py-1.5 text-sm font-medium ${
              tab === key ? "bg-sky-700 text-white" : "text-slate-600 hover:bg-slate-200"
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {tab === "organizations" && (
        <section className="space-y-4">
          <div className="flex items-center gap-3">
            <label htmlFor="admin-org-filter" className="text-xs font-medium text-slate-600">
              Filtrar por estado:
            </label>
            <select
              id="admin-org-filter"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
              className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm"
            >
              <option value="">Todos</option>
              <option value="draft">Borrador</option>
              <option value="pending_review">En revisión</option>
              <option value="approved">Aprobadas</option>
              <option value="rejected">Rechazadas</option>
              <option value="suspended">Suspendidas</option>
              <option value="closed">Cerradas</option>
            </select>
          </div>

          <div className="space-y-3">
            {orgs.map((org) => (
              <article key={org.public_id} className="rounded-xl border border-slate-200 bg-white p-5 shadow-sm">
                <div className="flex flex-wrap items-start justify-between gap-4">
                  <div>
                    <h2 className="font-semibold text-slate-900">
                      {org.display_name} <span className="text-xs font-normal text-slate-500">({org.legal_name})</span>
                    </h2>
                    <p className="text-xs text-slate-500">
                      Estado: <strong>{t.orgStatuses[org.status]}</strong>
                      {org.tax_id ? ` · CUIT: ${org.tax_id}` : ""}
                    </p>
                  </div>

                  {canGovern && (
                    <div className="flex flex-wrap items-center gap-2">
                      {org.status === "pending_review" && (
                        <>
                          <button
                            type="button"
                            onClick={() => void runAction(() => approveAdminOrganization(org.public_id), "Organización aprobada.")}
                            className="rounded-lg bg-emerald-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-emerald-800"
                          >
                            Aprobar
                          </button>
                          <input
                            placeholder="Motivo de rechazo"
                            value={rejectReasons[org.public_id] ?? ""}
                            onChange={(e) =>
                              setRejectReasons((prev) => ({ ...prev, [org.public_id]: e.target.value }))
                            }
                            className="rounded-lg border border-slate-300 px-2 py-1 text-xs"
                          />
                          <button
                            type="button"
                            onClick={() =>
                              void runAction(
                                () =>
                                  rejectAdminOrganization(
                                    org.public_id,
                                    rejectReasons[org.public_id] || "Documentación incompleta"
                                  ),
                                "Organización rechazada."
                              )
                            }
                            className="rounded-lg border border-rose-300 px-3 py-1.5 text-xs font-medium text-rose-700"
                          >
                            Rechazar
                          </button>
                        </>
                      )}

                      {org.status === "approved" && (
                        <>
                          <button
                            type="button"
                            onClick={() =>
                              void runAction(
                                () => suspendAdminOrganization(org.public_id),
                                "Organización suspendida (las cuentas personales siguen activas)."
                              )
                            }
                            className="rounded-lg border border-amber-300 px-3 py-1.5 text-xs font-medium text-amber-800"
                          >
                            Suspender
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void runAction(() => closeAdminOrganization(org.public_id), "Organización cerrada.")
                            }
                            className="rounded-lg border border-slate-300 px-3 py-1.5 text-xs text-slate-700"
                          >
                            Cerrar
                          </button>
                        </>
                      )}

                      {org.status === "suspended" && (
                        <button
                          type="button"
                          onClick={() =>
                            void runAction(() => reinstateAdminOrganization(org.public_id), "Organización reactivada.")
                          }
                          className="rounded-lg bg-sky-700 px-3 py-1.5 text-xs font-medium text-white"
                        >
                          Reactivar
                        </button>
                      )}
                    </div>
                  )}
                </div>
              </article>
            ))}
          </div>
        </section>
      )}

      {tab === "users" && (
        <section className="overflow-x-auto rounded-xl border border-slate-200 bg-white shadow-sm">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-200 bg-slate-50 text-xs uppercase text-slate-500">
              <tr>
                <th className="px-4 py-3">Usuario</th>
                <th className="px-4 py-3">Tipo</th>
                <th className="px-4 py-3">Estado</th>
                <th className="px-4 py-3">Acciones</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200">
              {users.map((u) => (
                <tr key={u.public_id}>
                  <td className="px-4 py-3">
                    <p className="font-medium text-slate-900">
                      {u.first_name} {u.last_name}
                    </p>
                    <p className="text-xs text-slate-500">{u.email}</p>
                  </td>
                  <td className="px-4 py-3 text-xs">{t.accountTypes[u.account_type]}</td>
                  <td className="px-4 py-3 text-xs">{u.status}</td>
                  <td className="px-4 py-3">
                    {canGovern && u.public_id !== user.public_id && (
                      <>
                        {u.status === "active" && (
                          <button
                            type="button"
                            onClick={() =>
                              void runAction(
                                () => suspendAdminUser(u.public_id),
                                "Usuario suspendido y sesiones revocadas."
                              )
                            }
                            className="rounded border border-rose-300 px-2.5 py-1 text-xs text-rose-700"
                          >
                            Suspender
                          </button>
                        )}
                        {u.status === "suspended" && (
                          <button
                            type="button"
                            onClick={() =>
                              void runAction(() => reactivateAdminUser(u.public_id), "Usuario reactivado.")
                            }
                            className="rounded border border-emerald-300 px-2.5 py-1 text-xs text-emerald-700"
                          >
                            Reactivar
                          </button>
                        )}
                      </>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      {tab === "audit" && (
        <section className="overflow-x-auto rounded-xl border border-slate-200 bg-white shadow-sm">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-200 bg-slate-50 uppercase text-slate-500">
              <tr>
                <th className="px-4 py-3">Fecha (UTC)</th>
                <th className="px-4 py-3">Acción</th>
                <th className="px-4 py-3">Resultado</th>
                <th className="px-4 py-3">Actor</th>
                <th className="px-4 py-3">Target</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200">
              {auditEvents.map((ev) => (
                <tr key={ev.id}>
                  <td className="px-4 py-2.5 font-mono text-slate-600">{ev.occurred_at}</td>
                  <td className="px-4 py-2.5 font-medium text-slate-900">{ev.action}</td>
                  <td className="px-4 py-2.5">{ev.outcome}</td>
                  <td className="px-4 py-2.5 text-slate-600">{ev.actor_email ?? "sistema"}</td>
                  <td className="px-4 py-2.5 text-slate-600">{ev.target_type ?? "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
    </div>
  );
}
