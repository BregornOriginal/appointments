import { useEffect, useState, type FormEvent } from "react";
import { Link, useSearchParams } from "react-router";
import { getCurrentLegalDocuments, registerAccount } from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { DocumentType, LegalDocument } from "../types/api";

export function RegisterPage() {
  const [searchParams] = useSearchParams();
  const initial = searchParams.get("tipo") === "clinic_staff" ? "clinic_staff" : "patient";

  const [accountType, setAccountType] = useState<"patient" | "clinic_staff">(initial);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [passwordConfirmation, setPasswordConfirmation] = useState("");
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [phone, setPhone] = useState("");
  const [birthDate, setBirthDate] = useState("");
  const [documentType, setDocumentType] = useState<"" | DocumentType>("");
  const [documentNumber, setDocumentNumber] = useState("");
  const [documentCountry, setDocumentCountry] = useState("AR");

  const [legalDocs, setLegalDocs] = useState<LegalDocument[]>([]);
  const [selectedDocIds, setSelectedDocIds] = useState<number[]>([]);
  const [loadingDocs, setLoadingDocs] = useState(true);

  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);

  useEffect(() => {
    void getCurrentLegalDocuments("es-AR")
      .then((docs) => setLegalDocs(docs))
      .catch(() => setError("No se pudieron cargar los documentos legales vigentes."))
      .finally(() => setLoadingDocs(false));
  }, []);

  function toggleDoc(id: number) {
    setSelectedDocIds((prev) => (prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]));
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    setSuccessMsg(null);

    try {
      const payload = {
        account_type: accountType,
        email,
        password,
        password_confirmation: passwordConfirmation,
        first_name: firstName,
        last_name: lastName,
        phone: phone.trim() || undefined,
        birth_date: accountType === "patient" ? birthDate : undefined,
        document_type: accountType === "patient" && documentType ? documentType : undefined,
        document_number: accountType === "patient" && documentType ? documentNumber : undefined,
        document_country: accountType === "patient" && documentType ? documentCountry : undefined,
        legal_document_ids: selectedDocIds
      };

      const res = await registerAccount(payload);
      setSuccessMsg(res.message);
    } catch (err) {
      if (err instanceof ApiClientError) {
        setError(err.formatDetails());
      } else {
        setError("No se pudo completar el registro.");
      }
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto max-w-2xl rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
      <h1 className="text-xl font-semibold text-slate-900">Crear cuenta</h1>
      <p className="mt-1 text-sm text-slate-600">
        Elegí si te registrás como paciente (mayor de 18 años) o como personal institucional.
      </p>

      {successMsg ? (
        <div className="mt-6 space-y-4">
          <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-sm text-emerald-900">
            <p className="font-medium">{successMsg}</p>
            <p className="mt-1 text-xs">
              En entorno local revisá Letter Opener (`backend/tmp/letter_opener/`) para abrir el enlace de verificación.
            </p>
          </div>
          <div className="flex gap-4 text-sm">
            <Link to="/verificar-email" className="font-medium text-sky-700 hover:underline">
              Ya tengo mi código de verificación
            </Link>
            <Link to="/ingresar" className="font-medium text-slate-700 hover:underline">
              Ir a iniciar sesión
            </Link>
          </div>
        </div>
      ) : (
        <form onSubmit={handleSubmit} className="mt-6 space-y-4">
          <div>
            <label htmlFor="reg-account-type" className="block text-sm font-medium text-slate-700">
              Tipo de cuenta
            </label>
            <select
              id="reg-account-type"
              value={accountType}
              onChange={(e) => setAccountType(e.target.value as "patient" | "clinic_staff")}
              className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
            >
              <option value="patient">Paciente (mayor de 18 años)</option>
              <option value="clinic_staff">Personal Institucional (Titular o Secretaría)</option>
            </select>
          </div>

          <div className="grid gap-4 sm:grid-cols-2">
            <div>
              <label htmlFor="reg-first-name" className="block text-sm font-medium text-slate-700">
                Nombre
              </label>
              <input
                id="reg-first-name"
                required
                value={firstName}
                onChange={(e) => setFirstName(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="reg-last-name" className="block text-sm font-medium text-slate-700">
                Apellido
              </label>
              <input
                id="reg-last-name"
                required
                value={lastName}
                onChange={(e) => setLastName(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
          </div>

          <div className="grid gap-4 sm:grid-cols-2">
            <div>
              <label htmlFor="reg-email" className="block text-sm font-medium text-slate-700">
                Correo electrónico
              </label>
              <input
                id="reg-email"
                type="email"
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="reg-phone" className="block text-sm font-medium text-slate-700">
                Teléfono (opcional)
              </label>
              <input
                id="reg-phone"
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                placeholder="+54 9 11 5555-0100"
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
          </div>

          {accountType === "patient" && (
            <div className="space-y-4 rounded-lg border border-slate-200 bg-slate-50 p-4">
              <div>
                <label htmlFor="reg-birth-date" className="block text-sm font-medium text-slate-700">
                  Fecha de nacimiento (obligatoria, mínimo 18 años)
                </label>
                <input
                  id="reg-birth-date"
                  type="date"
                  required
                  value={birthDate}
                  onChange={(e) => setBirthDate(e.target.value)}
                  className="mt-1 w-full max-w-xs rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                />
              </div>

              <div className="grid gap-3 sm:grid-cols-3">
                <div>
                  <label htmlFor="reg-doc-type" className="block text-xs font-medium text-slate-700">
                    Documento (opcional)
                  </label>
                  <select
                    id="reg-doc-type"
                    value={documentType}
                    onChange={(e) => setDocumentType(e.target.value as "" | DocumentType)}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-2 text-sm"
                  >
                    <option value="">Cargar más adelante</option>
                    <option value="dni">DNI</option>
                    <option value="passport">Pasaporte</option>
                    <option value="other">Otro</option>
                  </select>
                </div>
                {documentType && (
                  <>
                    <div>
                      <label htmlFor="reg-doc-number" className="block text-xs font-medium text-slate-700">
                        Número
                      </label>
                      <input
                        id="reg-doc-number"
                        required
                        value={documentNumber}
                        onChange={(e) => setDocumentNumber(e.target.value)}
                        className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                      />
                    </div>
                    <div>
                      <label htmlFor="reg-doc-country" className="block text-xs font-medium text-slate-700">
                        País (ISO-2)
                      </label>
                      <input
                        id="reg-doc-country"
                        required
                        maxLength={2}
                        value={documentCountry}
                        onChange={(e) => setDocumentCountry(e.target.value.toUpperCase())}
                        className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                      />
                    </div>
                  </>
                )}
              </div>
            </div>
          )}

          <div className="grid gap-4 sm:grid-cols-2">
            <div>
              <label htmlFor="reg-password" className="block text-sm font-medium text-slate-700">
                Contraseña (mínimo 12 caracteres)
              </label>
              <input
                id="reg-password"
                type="password"
                required
                minLength={12}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="reg-password-confirm" className="block text-sm font-medium text-slate-700">
                Confirmar contraseña
              </label>
              <input
                id="reg-password-confirm"
                type="password"
                required
                minLength={12}
                value={passwordConfirmation}
                onChange={(e) => setPasswordConfirmation(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
              />
            </div>
          </div>

          <fieldset className="space-y-2 rounded-lg border border-slate-200 p-4">
            <legend className="px-1 text-sm font-medium text-slate-800">
              Documentos legales vigentes
            </legend>
            {loadingDocs ? (
              <p className="text-xs text-slate-500">Cargando documentos legales...</p>
            ) : legalDocs.length === 0 ? (
              <p className="text-xs text-amber-700">No hay documentos legales publicados en el sistema.</p>
            ) : (
              legalDocs.map((doc) => {
                const required = doc.document_type === "terms_of_service" || doc.document_type === "privacy_notice";
                return (
                  <label key={doc.id} className="flex items-start gap-2.5 text-sm text-slate-700">
                    <input
                      type="checkbox"
                      checked={selectedDocIds.includes(doc.id)}
                      onChange={() => toggleDoc(doc.id)}
                      className="mt-1"
                    />
                    <span>
                      <strong>{doc.title}</strong> (v{doc.version}) {required ? "*" : "(opcional)"}
                      <span className="block text-xs text-slate-500">{doc.content}</span>
                    </span>
                  </label>
                );
              })
            )}
          </fieldset>

          {error && (
            <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-sm text-rose-800">
              {error}
            </div>
          )}

          <button
            type="submit"
            disabled={submitting}
            className="w-full rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800 disabled:opacity-60"
          >
            {submitting ? "Registrando..." : "Crear cuenta"}
          </button>
        </form>
      )}
    </div>
  );
}
