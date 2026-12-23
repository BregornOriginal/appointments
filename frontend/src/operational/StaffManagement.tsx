/* eslint-disable react-hooks/set-state-in-effect */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  ApiError,
  getProfessionalAccount,
  linkProfessionalAccount,
  listClinicMemberships,
  listProfessionals,
  saveClinicMembership,
  unlinkProfessionalAccount,
  createAccount,
} from "../api/client";
import type { ClinicMembership, Professional, ProfessionalAccountLinkage } from "../api/client";
import { useAuth } from "../auth/AuthProvider";
import { useOperationalClinic } from "./OperationalClinicContext";

function errorText(cause: unknown): string {
  if (cause instanceof ApiError) return `${cause.code}: ${cause.message}`;
  if (cause instanceof Error) return cause.message;
  return "The operation could not be completed.";
}

function isOwner(membership: ClinicMembership): boolean {
  return membership.roles.includes("owner");
}

function activeProfessional(membership: ClinicMembership): boolean {
  return membership.status === "active" && membership.roles.includes("professional");
}

export function StaffManagement({ onChanged }: { onChanged?: () => void }) {
  const { selectedClinicId, capabilities, refresh } = useOperationalClinic();
  const auth = useAuth();
  const generation = useRef(0);
  const mounted = useRef(true);
  const pendingRef = useRef(false);
  const [memberships, setMemberships] = useState<ClinicMembership[]>([]);
  const [selected, setSelected] = useState<ClinicMembership>();
  const [mode, setMode] = useState<"create" | "edit">("create");
  const [userId, setUserId] = useState("");
  const [status, setStatus] = useState<ClinicMembership["status"]>("active");
  const [roles, setRoles] = useState<string[]>(["secretary"]);
  const [loading, setLoading] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string>();
  const [message, setMessage] = useState<string>();

  const load = useCallback(async () => {
    if (!selectedClinicId || !capabilities.listMemberships) return;
    const request = ++generation.current;
    setLoading(true);
    setError(undefined);
    try {
      const values = await listClinicMemberships(selectedClinicId);
      if (!mounted.current || request !== generation.current) return;
      if (values.some((value) => value.clinic_id !== selectedClinicId))
        throw new Error("The membership response did not match the selected clinic.");
      setMemberships(values);
    } catch (cause) {
      if (mounted.current && request === generation.current) setError(errorText(cause));
    } finally {
      if (mounted.current && request === generation.current) setLoading(false);
    }
  }, [capabilities.listMemberships, selectedClinicId]);

  useEffect(() => {
    mounted.current = true;
    generation.current += 1;
    setMemberships([]);
    setSelected(undefined);
    setMode("create");
    setUserId("");
    setRoles(["secretary"]);
    setStatus("active");
    setError(undefined);
    setMessage(undefined);
    void load();
    return () => {
      mounted.current = false;
      generation.current += 1;
    };
  }, [load, selectedClinicId]);

  function choose(membership: ClinicMembership) {
    if (pendingRef.current) return;
    setSelected(membership);
    setMode("edit");
    setUserId(membership.user_id);
    setStatus(membership.status);
    setRoles(membership.roles.filter((role) => role !== "owner"));
    setError(undefined);
    setMessage(undefined);
  }

  async function save() {
    if (!selectedClinicId || pendingRef.current || !capabilities.manageMemberships) return;
    if (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(userId.trim())) {
      setError("Enter the provisioned internal UserId UUID.");
      return;
    }
    if (status === "active" && roles.length === 0) {
      setError("Seleccioná al menos un rol que no sea propietario.");
      return;
    }
    if (status === "inactive" && roles.length > 0) {
      setError("Las membresías inactivas no pueden tener roles.");
      return;
    }
    if (selected && isOwner(selected)) {
      setError("Las membresías de propietario están protegidas y no pueden cambiarse aquí.");
      return;
    }
    if (auth.userId === userId.trim()) {
      setError("Your own membership cannot be changed here.");
      return;
    }
    const request = ++generation.current;
    pendingRef.current = true;
    setPending(true);
    setError(undefined);
    setMessage(undefined);
    try {
      const value = await saveClinicMembership(selectedClinicId, userId.trim(), { status, roles });
      if (!mounted.current || request !== generation.current) return;
      if (value.clinic_id !== selectedClinicId || value.user_id !== userId.trim())
        throw new Error("The membership response did not match the requested user.");
      setMessage("Membresía guardada.");
      setSelected(value);
      setMode("edit");
      setMemberships((current) => {
        const rest = current.filter((item) => item.user_id !== value.user_id);
        return [...rest, value].sort((a, b) => a.user_id.localeCompare(b.user_id));
      });
      setPending(false);
      pendingRef.current = false;
      void load();
      refresh();
      onChanged?.();
    } catch (cause) {
      if (mounted.current && request === generation.current) setError(errorText(cause));
    } finally {
      pendingRef.current = false;
      if (mounted.current && request === generation.current) setPending(false);
    }
  }

  if (!selectedClinicId || !capabilities.listMemberships) return null;
  return (
    <section className="management-view" aria-labelledby="staff-title">
      <h3 id="staff-title">Personal</h3>
      <p className="form-hint">
        Usá el UserId interno provisionado exacto. No se aceptan nombres de usuario, correos ni
        subjects de Keycloak.
      </p>
      {error && <p role="alert">{error}</p>}
      {message && <p role="status">{message}</p>}
      {loading ? <p role="status">Cargando personal…</p> : null}
      {!loading && memberships.length === 0 && (
        <p role="status">No hay membresías en la clínica.</p>
      )}
      <ul className="management-list">
        {memberships.map((membership) => (
          <li key={membership.user_id}>
            <button type="button" disabled={isOwner(membership)} onClick={() => choose(membership)}>
              {membership.user_id} · {membership.status === "active" ? "activo" : "inactivo"} ·{" "}
              {membership.roles.join(", ")}
            </button>
            {isOwner(membership) && <span className="role-badge">Propietario protegido</span>}
          </li>
        ))}
      </ul>
      {capabilities.manageMemberships && (
        <form
          className="management-form"
          onSubmit={(event) => {
            event.preventDefault();
            void save();
          }}
        >
          <h4>{selected ? "Actualizar membresía" : "Agregar membresía provisionada"}</h4>
          <label>
            UserId interno
            <input
              value={userId}
              onChange={(event) => setUserId(event.target.value)}
              disabled={pending || mode === "edit"}
              readOnly={mode === "edit"}
            />
          </label>
          <label>
            Estado
            <select
              value={status}
              onChange={(event) => {
                const next = event.target.value as ClinicMembership["status"];
                setStatus(next);
                if (next === "inactive") setRoles([]);
                else if (roles.length === 0) setRoles(["secretary"]);
              }}
              disabled={pending}
            >
              <option value="active">activo</option>
              <option value="inactive">inactivo</option>
            </select>
          </label>
          <fieldset disabled={pending || status === "inactive"}>
            <legend>Roles</legend>
            {(["secretary", "professional"] as const).map((role) => (
              <label key={role}>
                <input
                  type="checkbox"
                  checked={roles.includes(role)}
                  onChange={(event) =>
                    setRoles((current) =>
                      event.target.checked
                        ? [...new Set([...current, role])]
                        : current.filter((item) => item !== role),
                    )
                  }
                />
                {role}
              </label>
            ))}
          </fieldset>
          <button type="submit" disabled={pending || Boolean(selected && isOwner(selected))}>
            Guardar membresía
          </button>
          <button
            type="button"
            disabled={pending}
            onClick={() => {
              setSelected(undefined);
              setMode("create");
              setUserId("");
              setStatus("active");
              setRoles(["secretary"]);
              setError(undefined);
              setMessage(undefined);
            }}
          >
            {mode === "edit" ? "Cancelar edición" : "Restablecer formulario"}
          </button>
        </form>
      )}
      {error && (
        <button type="button" onClick={() => void load()}>
          Retry staff
        </button>
      )}
    </section>
  );
}

export function AccountCreationForm() {
  const { selectedClinicId, capabilities, refresh } = useOperationalClinic();
  const [type, setType] = useState<"professional" | "secretary">("secretary");
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [password, setPassword] = useState("");
  const [message, setMessage] = useState("");
  if (!selectedClinicId || !capabilities.manageMemberships) return null;
  return (
    <form
      className="management-form"
      onSubmit={async (event) => {
        event.preventDefault();
        setMessage("");
        try {
          await createAccount({
            username,
            email,
            first_name: firstName,
            last_name: lastName,
            temporary_password: password,
            account_type: type,
            clinic_id: selectedClinicId,
          });
          setMessage("Account created. The user must change the temporary password.");
          setUsername("");
          setEmail("");
          setFirstName("");
          setLastName("");
          refresh();
          setPassword("");
        } catch {
          setMessage("The account could not be created.");
        }
      }}
    >
      <h4>Create account</h4>
      <label>
        Account type
        <select value={type} onChange={(e) => setType(e.target.value as typeof type)}>
          <option value="secretary">Secretary</option>
          <option value="professional">Professional</option>
        </select>
      </label>
      <label>
        Username
        <input required value={username} onChange={(e) => setUsername(e.target.value)} />
      </label>
      <label>
        Email
        <input required type="email" value={email} onChange={(e) => setEmail(e.target.value)} />
      </label>
      <label>
        First name
        <input required value={firstName} onChange={(e) => setFirstName(e.target.value)} />
      </label>
      <label>
        Last name
        <input required value={lastName} onChange={(e) => setLastName(e.target.value)} />
      </label>
      <label>
        Temporary password
        <input
          required
          minLength={8}
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
      </label>
      <button type="submit">Create account</button>
      {message && <p role="status">{message}</p>}
    </form>
  );
}

async function allProfessionals(clinicId: string, valid: () => boolean): Promise<Professional[]> {
  const result: Professional[] = [];
  const seen = new Set<string>();
  let cursor: string | undefined;
  for (;;) {
    const page = await listProfessionals(clinicId, cursor);
    if (!valid()) return result;
    result.push(...page.items);
    if (!page.next_cursor) return result;
    if (seen.has(page.next_cursor))
      throw new Error("Professional pagination returned a repeated cursor.");
    seen.add(page.next_cursor);
    cursor = page.next_cursor;
  }
}

export function ProfessionalAccountManagement() {
  const { selectedClinicId, capabilities, refresh } = useOperationalClinic();
  const generation = useRef(0);
  const pendingRef = useRef(false);
  const [professionals, setProfessionals] = useState<Professional[]>([]);
  const [memberships, setMemberships] = useState<ClinicMembership[]>([]);
  const [selected, setSelected] = useState<Professional>();
  const [linkage, setLinkage] = useState<ProfessionalAccountLinkage>();
  const [userId, setUserId] = useState("");
  const [loading, setLoading] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string>();
  const [message, setMessage] = useState<string>();

  useEffect(() => {
    const request = ++generation.current;
    setProfessionals([]);
    setMemberships([]);
    setSelected(undefined);
    setLinkage(undefined);
    setUserId("");
    setError(undefined);
    setMessage(undefined);
    if (!selectedClinicId || !capabilities.manageAccountLinkage) return;
    setLoading(true);
    void Promise.all([
      allProfessionals(selectedClinicId, () => request === generation.current),
      listClinicMemberships(selectedClinicId),
    ])
      .then(([all, staff]) => {
        if (request !== generation.current) return;
        if (
          all.some((item) => item.clinic_id !== selectedClinicId) ||
          staff.some((item) => item.clinic_id !== selectedClinicId)
        )
          throw new Error("The linkage resources did not match the selected clinic.");
        setProfessionals(all);
        setMemberships(staff);
      })
      .catch((cause) => {
        if (request === generation.current) setError(errorText(cause));
      })
      .finally(() => {
        if (request === generation.current) setLoading(false);
      });
    return () => {
      generation.current += 1;
    };
  }, [capabilities.manageAccountLinkage, selectedClinicId]);

  async function choose(professional: Professional) {
    if (!selectedClinicId || pendingRef.current) return;
    const request = ++generation.current;
    setSelected(professional);
    setLinkage(undefined);
    setUserId("");
    setError(undefined);
    try {
      const value = await getProfessionalAccount(selectedClinicId, professional.professional_id);
      if (
        request !== generation.current ||
        value.clinic_id !== selectedClinicId ||
        value.professional_id !== professional.professional_id
      )
        return;
      setLinkage(value);
      setUserId(value.user_id ?? "");
    } catch (cause) {
      if (request === generation.current) setError(errorText(cause));
    }
  }

  async function mutate(action: () => Promise<ProfessionalAccountLinkage | void>, success: string) {
    if (!selectedClinicId || !selected || pendingRef.current || !linkage) return;
    pendingRef.current = true;
    const request = ++generation.current;
    setPending(true);
    setError(undefined);
    setMessage(undefined);
    try {
      const result = await action();
      if (request !== generation.current) return;
      if (
        result &&
        (result.clinic_id !== selectedClinicId ||
          result.professional_id !== selected.professional_id)
      )
        throw new Error("The linkage response did not match the selected resource.");
      setMessage(success);
      if (result) {
        setLinkage(result);
        setUserId(result.user_id ?? "");
      } else setLinkage({ ...linkage, user_id: null });
      setPending(false);
      pendingRef.current = false;
      refresh();
      void choose(selected);
    } catch (cause) {
      if (request === generation.current) setError(errorText(cause));
    } finally {
      pendingRef.current = false;
      if (request === generation.current) setPending(false);
    }
  }

  if (!selectedClinicId || !capabilities.manageAccountLinkage) return null;
  const eligible = memberships.filter(activeProfessional);
  const existingOther = Boolean(linkage?.user_id && linkage.user_id !== userId);
  return (
    <section className="management-view" aria-labelledby="linkage-title">
      <h3 id="linkage-title">Vinculación de cuenta profesional</h3>
      {error && <p role="alert">{error}</p>}
      {message && <p role="status">{message}</p>}
      {loading ? <p role="status">Cargando vinculación…</p> : null}
      <label>
        Professional
        <select
          value={selected?.professional_id ?? ""}
          onChange={(event) => {
            const value = professionals.find((item) => item.professional_id === event.target.value);
            if (value) void choose(value);
          }}
          disabled={loading || pending}
        >
          <option value="">Seleccionar profesional</option>
          {professionals.map((professional) => (
            <option key={professional.professional_id} value={professional.professional_id}>
              {professional.name} ({professional.active ? "activo" : "inactivo"})
            </option>
          ))}
        </select>
      </label>
      {selected && linkage && (
        <>
          <p>
            {selected.name} · {selected.active ? "activo" : "inactivo"} ·{" "}
            {linkage.user_id ? `vinculado a ${linkage.user_id}` : "sin vincular"}
          </p>
          {linkage.user_id && (
            <button
              type="button"
              disabled={pending}
              onClick={() => {
                if (window.confirm("Remove this professional account linkage?"))
                  void mutate(
                    () => unlinkProfessionalAccount(selectedClinicId, selected.professional_id),
                    "Professional account unlinked.",
                  );
              }}
            >
              Desvincular cuenta
            </button>
          )}
          {selected.active && !linkage.user_id && (
            <form
              className="management-form"
              onSubmit={(event) => {
                event.preventDefault();
                if (userId)
                  void mutate(
                    () =>
                      linkProfessionalAccount(selectedClinicId, selected.professional_id, userId),
                    "Professional account linked.",
                  );
              }}
            >
              <label>
                Membresía profesional activa elegible
                <select
                  value={userId}
                  onChange={(event) => setUserId(event.target.value)}
                  disabled={pending}
                >
                  <option value="">Seleccionar UserId interno</option>
                  {eligible.map((membership) => (
                    <option key={membership.user_id} value={membership.user_id}>
                      {membership.user_id} ({membership.roles.join(", ")})
                    </option>
                  ))}
                </select>
              </label>
              <button type="submit" disabled={pending || !userId}>
                Vincular cuenta
              </button>
            </form>
          )}
          {linkage.user_id && existingOther && (
            <p role="alert">
              An existing linkage must be unlinked before another account can be selected.
            </p>
          )}
        </>
      )}
      {error && (
        <button type="button" onClick={() => selected && void choose(selected)}>
          Retry linkage
        </button>
      )}
    </section>
  );
}
