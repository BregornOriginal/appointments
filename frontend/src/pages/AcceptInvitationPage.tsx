import { useEffect, useState } from "react";
import { Link, useNavigate, useSearchParams } from "react-router";
import { useAuth } from "../context/AuthContext";
import { acceptInvitation, previewInvitation } from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { InvitationPreview } from "../types/api";

export function AcceptInvitationPage() {
  const [searchParams] = useSearchParams();
  const token = searchParams.get("token") ?? "";
  const { user, refreshSession } = useAuth();
  const navigate = useNavigate();

  const [preview, setPreview] = useState<InvitationPreview | null>(null);
  const [loading, setLoading] = useState(Boolean(token));
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!token) return;
    void previewInvitation(token)
      .then((data) => setPreview(data))
      .catch((err) => setError(err instanceof ApiClientError ? err.message : "Invitación inválida."))
      .finally(() => setLoading(false));
  }, [token]);

  async function handleAccept() {
    setSubmitting(true);
    setError(null);
    try {
      await acceptInvitation(token);
      await refreshSession();
      navigate("/institucional");
    } catch (err) {
      setError(err instanceof ApiClientError ? err.message : "No se pudo aceptar la invitación.");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto max-w-lg rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
      <h1 className="text-xl font-semibold text-slate-900">Invitación institucional</h1>
      {!token && <p className="mt-3 text-sm text-rose-700">Falta el token de invitación en el enlace.</p>}
      {loading && <p className="mt-3 text-sm text-slate-500">Consultando invitación...</p>}

      {preview && (
        <div className="mt-4 space-y-4 text-sm text-slate-700">
          <p>
            Organización: <strong>{preview.organization_display_name}</strong>
          </p>
          <p>
            Rol asignado: <strong>Secretaría</strong> · Estado: <strong>{preview.status}</strong>
          </p>

          {!preview.usable ? (
            <div className="rounded-lg border border-amber-200 bg-amber-50 p-3 text-amber-800">
              Esta invitación ya no está disponible para aceptar.
            </div>
          ) : !user ? (
            <div className="space-y-3 rounded-lg border border-sky-200 bg-sky-50 p-4">
              <p>Para aceptar esta invitación debés iniciar sesión con tu cuenta institucional verificada.</p>
              <div className="flex gap-3">
                <Link
                  to={`/ingresar?tipo=clinic_staff&redirect=${encodeURIComponent(`/invitaciones/aceptar?token=${token}`)}`}
                  className="rounded-lg bg-sky-700 px-3 py-1.5 font-medium text-white hover:bg-sky-800"
                >
                  Ingresar como personal institucional
                </Link>
                <Link
                  to="/registro?tipo=clinic_staff"
                  className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-700"
                >
                  Registrarme
                </Link>
              </div>
            </div>
          ) : user.account_type !== "clinic_staff" ? (
            <div className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-rose-800">
              Tu sesión actual corresponde a otro tipo de cuenta. Cerrá sesión e ingresá con una cuenta de Personal
              Institucional cuyo correo coincida con la invitación.
            </div>
          ) : (
            <button
              type="button"
              disabled={submitting}
              onClick={handleAccept}
              className="rounded-lg bg-sky-700 px-4 py-2 font-medium text-white hover:bg-sky-800 disabled:opacity-60"
            >
              {submitting ? "Aceptando..." : "Aceptar invitación"}
            </button>
          )}
        </div>
      )}

      {error && (
        <div role="alert" className="mt-4 rounded-lg border border-rose-200 bg-rose-50 p-3 text-sm text-rose-800">
          {error}
        </div>
      )}
    </div>
  );
}
