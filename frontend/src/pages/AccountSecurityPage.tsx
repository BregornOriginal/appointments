import { useEffect, useState, type FormEvent } from "react";
import { Navigate } from "react-router";
import { useAuth } from "../context/AuthContext";
import {
  changeMyPassword,
  listActiveSessions,
  listMyLegalAcceptances,
  revokeOtherSessions,
  revokeSession,
  updateMyProfile
} from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { LegalAcceptanceItem, SessionItem } from "../types/api";

export function AccountSecurityPage() {
  const { user, loading, refreshSession } = useAuth();
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [phone, setPhone] = useState("");
  const [profileMsg, setProfileMsg] = useState<string | null>(null);
  const [profileErr, setProfileErr] = useState<string | null>(null);

  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [passwordMsg, setPasswordMsg] = useState<string | null>(null);
  const [passwordErr, setPasswordErr] = useState<string | null>(null);

  const [sessions, setSessions] = useState<SessionItem[]>([]);
  const [acceptances, setAcceptances] = useState<LegalAcceptanceItem[]>([]);
  const [sessionsLoading, setSessionsLoading] = useState(true);

  useEffect(() => {
    if (!user) return;
    setFirstName(user.profile?.first_name ?? "");
    setLastName(user.profile?.last_name ?? "");
    setPhone(user.profile?.phone ?? "");

    setSessionsLoading(true);
    void Promise.all([listActiveSessions(), listMyLegalAcceptances()])
      .then(([sess, acc]) => {
        setSessions(sess);
        setAcceptances(acc);
      })
      .finally(() => setSessionsLoading(false));
  }, [user]);

  if (loading) return <p className="text-sm text-slate-500">Cargando cuenta...</p>;
  if (!user) return <Navigate to="/ingresar" replace />;

  async function handleProfileSubmit(e: FormEvent) {
    e.preventDefault();
    setProfileMsg(null);
    setProfileErr(null);
    try {
      await updateMyProfile({
        profile: { first_name: firstName, last_name: lastName, phone: phone.trim() || null }
      });
      await refreshSession();
      setProfileMsg("Perfil actualizado correctamente.");
    } catch (err) {
      setProfileErr(err instanceof ApiClientError ? err.formatDetails() : "Error al actualizar perfil.");
    }
  }

  async function handlePasswordSubmit(e: FormEvent) {
    e.preventDefault();
    setPasswordMsg(null);
    setPasswordErr(null);
    try {
      const res = await changeMyPassword({
        current_password: currentPassword,
        password: newPassword,
        password_confirmation: confirmPassword
      });
      setCurrentPassword("");
      setNewPassword("");
      setConfirmPassword("");
      setPasswordMsg(res.message);
      setSessions(await listActiveSessions());
    } catch (err) {
      setPasswordErr(err instanceof ApiClientError ? err.formatDetails() : "Error al cambiar contraseña.");
    }
  }

  async function handleRevokeSession(publicId: string) {
    await revokeSession(publicId);
    setSessions(await listActiveSessions());
  }

  async function handleRevokeOthers() {
    await revokeOtherSessions(false);
    setSessions(await listActiveSessions());
  }

  return (
    <div className="space-y-8">
      <h1 className="text-2xl font-semibold text-slate-900">Mi Cuenta y Seguridad</h1>

      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <h2 className="text-lg font-semibold text-slate-900">Datos personales</h2>
          <form onSubmit={handleProfileSubmit} className="mt-4 space-y-3">
            <div>
              <label htmlFor="sec-first-name" className="block text-xs font-medium text-slate-700">
                Nombre
              </label>
              <input
                id="sec-first-name"
                required
                value={firstName}
                onChange={(e) => setFirstName(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="sec-last-name" className="block text-xs font-medium text-slate-700">
                Apellido
              </label>
              <input
                id="sec-last-name"
                required
                value={lastName}
                onChange={(e) => setLastName(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="sec-phone" className="block text-xs font-medium text-slate-700">
                Teléfono
              </label>
              <input
                id="sec-phone"
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            {profileErr && <p className="text-xs text-rose-700">{profileErr}</p>}
            {profileMsg && <p className="text-xs text-emerald-700">{profileMsg}</p>}
            <button
              type="submit"
              className="rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
            >
              Guardar perfil
            </button>
          </form>
        </section>

        <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <h2 className="text-lg font-semibold text-slate-900">Cambiar contraseña</h2>
          <form onSubmit={handlePasswordSubmit} className="mt-4 space-y-3">
            <div>
              <label htmlFor="pwd-current" className="block text-xs font-medium text-slate-700">
                Contraseña actual
              </label>
              <input
                id="pwd-current"
                type="password"
                required
                value={currentPassword}
                onChange={(e) => setCurrentPassword(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="pwd-new" className="block text-xs font-medium text-slate-700">
                Nueva contraseña (mín. 12 caracteres)
              </label>
              <input
                id="pwd-new"
                type="password"
                required
                minLength={12}
                value={newPassword}
                onChange={(e) => setNewPassword(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="pwd-confirm" className="block text-xs font-medium text-slate-700">
                Confirmar nueva contraseña
              </label>
              <input
                id="pwd-confirm"
                type="password"
                required
                minLength={12}
                value={confirmPassword}
                onChange={(e) => setConfirmPassword(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            {passwordErr && <p className="text-xs text-rose-700">{passwordErr}</p>}
            {passwordMsg && <p className="text-xs text-emerald-700">{passwordMsg}</p>}
            <button
              type="submit"
              className="rounded-lg bg-slate-900 px-4 py-2 text-sm font-medium text-white hover:bg-slate-800"
            >
              Actualizar contraseña
            </button>
          </form>
        </section>
      </div>

      <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-lg font-semibold text-slate-900">Sesiones activas</h2>
          <button
            type="button"
            onClick={handleRevokeOthers}
            className="rounded-lg border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100"
          >
            Cerrar todas las demás sesiones
          </button>
        </div>

        {sessionsLoading ? (
          <p className="mt-3 text-sm text-slate-500">Cargando sesiones...</p>
        ) : (
          <ul className="mt-4 divide-y divide-slate-200 text-sm">
            {sessions.map((s) => (
              <li key={s.public_id} className="flex flex-wrap items-center justify-between gap-2 py-3">
                <div>
                  <p className="font-medium text-slate-800">
                    {s.current ? "Sesión actual" : "Otra sesión"}{" "}
                    <span className="font-mono text-xs text-slate-500">({s.public_id.slice(0, 8)})</span>
                  </p>
                  <p className="text-xs text-slate-500">
                    IP: {s.ip_address ?? "N/D"} · Última actividad: {new Date(s.last_seen_at).toLocaleString("es-AR")}
                  </p>
                </div>
                {!s.current && (
                  <button
                    type="button"
                    onClick={() => handleRevokeSession(s.public_id)}
                    className="rounded-lg border border-rose-200 px-3 py-1 text-xs font-medium text-rose-700 hover:bg-rose-50"
                  >
                    Revocar
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
        <h2 className="text-lg font-semibold text-slate-900">Documentos legales aceptados</h2>
        {acceptances.length === 0 ? (
          <p className="mt-3 text-sm text-slate-500">Sin aceptaciones registradas.</p>
        ) : (
          <ul className="mt-3 space-y-2 text-sm text-slate-700">
            {acceptances.map((a) => (
              <li key={`${a.legal_document_id}-${a.accepted_at}`} className="rounded-lg bg-slate-50 px-3 py-2">
                <strong>{a.title}</strong> (v{a.version}, {a.locale}) — aceptado el{" "}
                {new Date(a.accepted_at).toLocaleString("es-AR")}
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
