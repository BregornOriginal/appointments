import { useState, type FormEvent } from "react";
import { Link, useNavigate, useSearchParams } from "react-router";
import { useAuth } from "../context/AuthContext";
import { resendConfirmation } from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { AccountType } from "../types/api";

export function LoginPage() {
  const [searchParams] = useSearchParams();
  const initialType = (searchParams.get("tipo") as AccountType) || "patient";
  const redirect = searchParams.get("redirect");

  const [accountType, setAccountType] = useState<AccountType>(
    ["patient", "clinic_staff", "platform_staff"].includes(initialType) ? initialType : "patient"
  );
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [unverified, setUnverified] = useState(false);
  const [resendMsg, setResendMsg] = useState<string | null>(null);

  const { signIn } = useAuth();
  const navigate = useNavigate();

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    setUnverified(false);
    setResendMsg(null);

    try {
      const user = await signIn(email, password, accountType);
      if (redirect) {
        navigate(redirect);
      } else if (user.account_type === "patient") {
        navigate("/paciente");
      } else if (user.account_type === "clinic_staff") {
        navigate("/institucional");
      } else {
        navigate("/admin");
      }
    } catch (err) {
      if (err instanceof ApiClientError) {
        setError(err.message);
        if (err.code === "email_unverified") {
          setUnverified(true);
        }
      } else {
        setError("No se pudo iniciar sesión. Intentá nuevamente.");
      }
    } finally {
      setSubmitting(false);
    }
  }

  async function handleResend() {
    if (accountType === "platform_staff") return;
    try {
      const res = await resendConfirmation(email, accountType);
      setResendMsg(res.message);
    } catch {
      setResendMsg("No pudimos reenviar el correo de verificación en este momento.");
    }
  }

  return (
    <div className="mx-auto max-w-md rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
      <h1 className="text-xl font-semibold text-slate-900">Iniciar sesión</h1>
      <p className="mt-1 text-sm text-slate-600">
        Seleccioná el tipo de cuenta con el que querés ingresar.
      </p>

      <form onSubmit={handleSubmit} className="mt-6 space-y-4">
        <div>
          <label htmlFor="login-account-type" className="block text-sm font-medium text-slate-700">
            Tipo de cuenta
          </label>
          <select
            id="login-account-type"
            value={accountType}
            onChange={(e) => setAccountType(e.target.value as AccountType)}
            className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
          >
            <option value="patient">Paciente</option>
            <option value="clinic_staff">Personal Institucional (Titular / Secretaría)</option>
            <option value="platform_staff">Administrador de Plataforma</option>
          </select>
        </div>

        <div>
          <label htmlFor="login-email" className="block text-sm font-medium text-slate-700">
            Correo electrónico
          </label>
          <input
            id="login-email"
            type="email"
            required
            autoComplete="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
        </div>

        <div>
          <label htmlFor="login-password" className="block text-sm font-medium text-slate-700">
            Contraseña
          </label>
          <input
            id="login-password"
            type="password"
            required
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
        </div>

        {error && (
          <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-sm text-rose-800">
            <p>{error}</p>
            {unverified && accountType !== "platform_staff" && (
              <button
                type="button"
                onClick={handleResend}
                className="mt-2 text-xs font-semibold text-sky-800 underline"
              >
                Reenviar correo de verificación
              </button>
            )}
          </div>
        )}

        {resendMsg && (
          <div className="rounded-lg border border-sky-200 bg-sky-50 p-3 text-sm text-sky-800">
            {resendMsg}
          </div>
        )}

        <button
          type="submit"
          disabled={submitting}
          className="w-full rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800 disabled:opacity-60"
        >
          {submitting ? "Ingresando..." : "Ingresar"}
        </button>
      </form>

      <div className="mt-5 flex flex-wrap justify-between gap-2 text-xs text-slate-600">
        <Link to="/recuperar-contrasena" className="text-sky-700 hover:underline">
          ¿Olvidaste tu contraseña?
        </Link>
        <Link to="/registro" className="text-sky-700 hover:underline">
          Crear una cuenta nueva
        </Link>
      </div>
    </div>
  );
}
