import { useEffect, useState, type FormEvent } from "react";
import { Link, Navigate, useNavigate } from "react-router";
import { useAuth } from "../context/AuthContext";
import { deactivateMyAccount, updateMyProfile } from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { DocumentType } from "../types/api";

export function PatientPortalPage() {
  const { user, loading, refreshSession } = useAuth();
  const navigate = useNavigate();

  const [documentType, setDocumentType] = useState<"" | DocumentType>("");
  const [documentNumber, setDocumentNumber] = useState("");
  const [documentCountry, setDocumentCountry] = useState("AR");
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirmDeactivate, setConfirmDeactivate] = useState(false);

  useEffect(() => {
    if (!user?.patient_profile) return;
    setDocumentType(user.patient_profile.document_type ?? "");
    setDocumentNumber(user.patient_profile.document_number ?? "");
    setDocumentCountry(user.patient_profile.document_country ?? "AR");
  }, [user]);

  if (loading) return <p className="text-sm text-slate-500">Cargando portal de pacientes...</p>;
  if (!user) return <Navigate to="/ingresar?tipo=patient" replace />;
  if (user.account_type !== "patient") {
    return (
      <div className="rounded-xl border border-amber-200 bg-amber-50 p-6 text-sm text-amber-900">
        Esta sección es exclusiva para cuentas de tipo Paciente.
      </div>
    );
  }

  async function handleDocSubmit(e: FormEvent) {
    e.preventDefault();
    setSaving(true);
    setMessage(null);
    setError(null);
    try {
      await updateMyProfile({
        patient_profile: documentType
          ? {
              document_type: documentType,
              document_number: documentNumber,
              document_country: documentCountry
            }
          : { document_type: null, document_number: null, document_country: null }
      });
      await refreshSession();
      setMessage("Datos de identificación actualizados.");
    } catch (err) {
      setError(err instanceof ApiClientError ? err.formatDetails() : "No se pudo actualizar.");
    } finally {
      setSaving(false);
    }
  }

  async function handleDeactivate() {
    await deactivateMyAccount();
    await refreshSession();
    navigate("/");
  }

  return (
    <div className="space-y-8">
      <header className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-slate-900">Portal de Pacientes</h1>
          <p className="text-sm text-slate-600">
            Hola, {user.profile?.first_name} {user.profile?.last_name}. Fecha de nacimiento registrada:{" "}
            <strong>{user.patient_profile?.birth_date}</strong>.
          </p>
        </div>
        <Link
          to="/"
          className="rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
        >
          Explorar clínicas publicadas
        </Link>
      </header>

      <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
        <h2 className="text-lg font-semibold text-slate-900">Documento de identidad (opcional hasta primer turno)</h2>
        <form onSubmit={handleDocSubmit} className="mt-4 grid gap-4 sm:grid-cols-3">
          <div>
            <label htmlFor="pat-doc-type" className="block text-xs font-medium text-slate-700">
              Tipo
            </label>
            <select
              id="pat-doc-type"
              value={documentType}
              onChange={(e) => setDocumentType(e.target.value as "" | DocumentType)}
              className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
            >
              <option value="">Sin cargar</option>
              <option value="dni">DNI</option>
              <option value="passport">Pasaporte</option>
              <option value="other">Otro</option>
            </select>
          </div>
          <div>
            <label htmlFor="pat-doc-num" className="block text-xs font-medium text-slate-700">
              Número
            </label>
            <input
              id="pat-doc-num"
              disabled={!documentType}
              value={documentNumber}
              onChange={(e) => setDocumentNumber(e.target.value)}
              className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
            />
          </div>
          <div>
            <label htmlFor="pat-doc-country" className="block text-xs font-medium text-slate-700">
              País (ISO-2)
            </label>
            <input
              id="pat-doc-country"
              disabled={!documentType}
              maxLength={2}
              value={documentCountry}
              onChange={(e) => setDocumentCountry(e.target.value.toUpperCase())}
              className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
            />
          </div>
          <div className="sm:col-span-3 space-y-2">
            {error && <p className="text-xs text-rose-700">{error}</p>}
            {message && <p className="text-xs text-emerald-700">{message}</p>}
            <button
              type="submit"
              disabled={saving}
              className="rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
            >
              {saving ? "Guardando..." : "Guardar identificación"}
            </button>
          </div>
        </form>
      </section>

      <section className="rounded-xl border border-rose-200 bg-white p-6 shadow-sm">
        <h2 className="text-lg font-semibold text-rose-900">Desactivación controlada de cuenta</h2>
        <p className="mt-1 text-sm text-slate-600">
          Al desactivar tu cuenta se cerrarán inmediatamente todas tus sesiones activas y ya no podrás ingresar.
        </p>
        {!confirmDeactivate ? (
          <button
            type="button"
            onClick={() => setConfirmDeactivate(true)}
            className="mt-4 rounded-lg border border-rose-300 px-4 py-2 text-sm font-medium text-rose-700 hover:bg-rose-50"
          >
            Solicitar desactivación de cuenta
          </button>
        ) : (
          <div className="mt-4 flex flex-wrap items-center gap-3">
            <button
              type="button"
              onClick={handleDeactivate}
              className="rounded-lg bg-rose-700 px-4 py-2 text-sm font-medium text-white hover:bg-rose-800"
            >
              Confirmar desactivación
            </button>
            <button
              type="button"
              onClick={() => setConfirmDeactivate(false)}
              className="rounded-lg border border-slate-300 px-4 py-2 text-sm text-slate-700"
            >
              Cancelar
            </button>
          </div>
        )}
      </section>
    </div>
  );
}
