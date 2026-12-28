import { useState, type FormEvent } from "react";
import { Link, useSearchParams } from "react-router";
import { completePasswordReset, requestPasswordReset } from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { AccountType } from "../types/api";

export function ForgotPasswordPage() {
  const [accountType, setAccountType] = useState<AccountType>("patient");
  const [email, setEmail] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    setMessage(null);
    try {
      const res = await requestPasswordReset(email, accountType);
      setMessage(res.message);
    } catch (err) {
      setError(err instanceof ApiClientError ? err.message : "Error al solicitar recuperación.");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto max-w-md rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
      <h1 className="text-xl font-semibold text-slate-900">Recuperar contraseña</h1>
      <form onSubmit={handleSubmit} className="mt-4 space-y-4">
        <div>
          <label htmlFor="forgot-type" className="block text-sm font-medium text-slate-700">
            Tipo de cuenta
          </label>
          <select
            id="forgot-type"
            value={accountType}
            onChange={(e) => setAccountType(e.target.value as AccountType)}
            className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
          >
            <option value="patient">Paciente</option>
            <option value="clinic_staff">Personal Institucional</option>
            <option value="platform_staff">Administrador de Plataforma</option>
          </select>
        </div>
        <div>
          <label htmlFor="forgot-email" className="block text-sm font-medium text-slate-700">
            Correo electrónico
          </label>
          <input
            id="forgot-email"
            type="email"
            required
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
        </div>
        {error && (
          <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-sm text-rose-800">
            {error}
          </div>
        )}
        {message && (
          <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-3 text-sm text-emerald-900">
            {message}
          </div>
        )}
        <button
          type="submit"
          disabled={submitting}
          className="w-full rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
        >
          {submitting ? "Enviando..." : "Enviar instrucciones"}
        </button>
      </form>
      <p className="mt-4 text-xs text-slate-600">
        <Link to="/ingresar" className="text-sky-700 hover:underline">
          ← Volver a iniciar sesión
        </Link>
      </p>
    </div>
  );
}

export function ResetPasswordPage() {
  const [searchParams] = useSearchParams();
  const [token, setToken] = useState(searchParams.get("token") ?? "");
  const [password, setPassword] = useState("");
  const [passwordConfirmation, setPasswordConfirmation] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    setMessage(null);
    try {
      const res = await completePasswordReset({
        token,
        password,
        password_confirmation: passwordConfirmation
      });
      setMessage(res.message);
    } catch (err) {
      setError(err instanceof ApiClientError ? err.formatDetails() : "No se pudo restablecer la contraseña.");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto max-w-md rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
      <h1 className="text-xl font-semibold text-slate-900">Definir nueva contraseña</h1>
      <form onSubmit={handleSubmit} className="mt-4 space-y-4">
        <div>
          <label htmlFor="reset-token" className="block text-sm font-medium text-slate-700">
            Token de recuperación
          </label>
          <input
            id="reset-token"
            required
            value={token}
            onChange={(e) => setToken(e.target.value)}
            className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="reset-pass" className="block text-sm font-medium text-slate-700">
            Nueva contraseña (mínimo 12 caracteres)
          </label>
          <input
            id="reset-pass"
            type="password"
            required
            minLength={12}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="reset-pass-confirm" className="block text-sm font-medium text-slate-700">
            Confirmar contraseña
          </label>
          <input
            id="reset-pass-confirm"
            type="password"
            required
            minLength={12}
            value={passwordConfirmation}
            onChange={(e) => setPasswordConfirmation(e.target.value)}
            className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
        </div>
        {error && (
          <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-sm text-rose-800">
            {error}
          </div>
        )}
        {message && (
          <div className="space-y-2 rounded-lg border border-emerald-200 bg-emerald-50 p-3 text-sm text-emerald-900">
            <p>{message}</p>
            <Link to="/ingresar" className="font-semibold text-sky-800 underline">
              Ir a iniciar sesión
            </Link>
          </div>
        )}
        <button
          type="submit"
          disabled={submitting}
          className="w-full rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
        >
          {submitting ? "Actualizando..." : "Guardar nueva contraseña"}
        </button>
      </form>
    </div>
  );
}
