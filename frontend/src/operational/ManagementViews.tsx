/* eslint-disable react-hooks/set-state-in-effect */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ApiError,
  createProfessional,
  createService,
  getProfessional,
  getService,
  listProfessionalServices,
  listMyProfessionalServices,
  listProfessionals,
  listServiceProfessionals,
  listServices,
  renameProfessional,
  setProfessionalActive,
  setProfessionalService,
  setServiceActive,
  updateService,
} from "../api/client";
import type { Page, Professional, Service } from "../api/client";
import { useOperationalClinic } from "./OperationalClinicContext";

type Loader<T> = (clinicId: string, cursor?: string) => Promise<Page<T>>;
type Scope = { current(): boolean; invalidate(): void; begin(): () => boolean };

function useScope(clinicId?: string): Scope {
  const generation = useRef(0);
  const clinicRef = useRef(clinicId);
  useEffect(() => {
    generation.current += 1;
    clinicRef.current = clinicId;
  }, [clinicId]);
  return useMemo(
    () => ({
      current: () => clinicRef.current === clinicId,
      invalidate: () => {
        generation.current += 1;
      },
      begin: () => {
        const token = ++generation.current;
        const origin = clinicId;
        return () => token === generation.current && origin === clinicRef.current;
      },
    }),
    [clinicId],
  );
}

function errorText(cause: unknown): string {
  if (cause instanceof ApiError) return `${cause.code}: ${cause.message}`;
  return "No se pudo completar la operación.";
}
function displayPrice(cents: number): string {
  return `${new Intl.NumberFormat("es-AR", { minimumFractionDigits: 2 }).format(cents / 100)} unidades monetarias`;
}
function Notice({ error, message }: { error?: string; message?: string }) {
  return (
    <>{error ? <p role="alert">{error}</p> : message ? <p role="status">{message}</p> : null}</>
  );
}

function useClinicResource<T>(loader: Loader<T>) {
  const { selectedClinicId } = useOperationalClinic();
  const scope = useScope(selectedClinicId);
  const [items, setItems] = useState<T[]>([]);
  const [cursor, setCursor] = useState<string>();
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();
  const load = useCallback(
    async (next?: string) => {
      if (!selectedClinicId) return;
      const valid = scope.begin();
      setLoading(true);
      setError(undefined);
      try {
        const page = await loader(selectedClinicId, next);
        if (
          !valid() ||
          page.items.some(
            (item) =>
              typeof item === "object" &&
              item !== null &&
              "clinic_id" in item &&
              item.clinic_id !== selectedClinicId,
          )
        )
          return;
        setItems(page.items);
        setCursor(next);
        setNextCursor(page.next_cursor);
      } catch (cause) {
        if (valid()) setError(errorText(cause));
      } finally {
        if (valid()) setLoading(false);
      }
    },
    [loader, scope, selectedClinicId],
  );
  useEffect(() => {
    setItems([]);
    setCursor(undefined);
    setNextCursor(null);
    void load();
  }, [load, selectedClinicId]);
  return { items, cursor, nextCursor, loading, error, load, scope };
}

export function ProfessionalManagement({ onChanged }: { onChanged?: () => void }) {
  const { selectedClinicId, capabilities } = useOperationalClinic();
  const resource = useClinicResource(listProfessionals);
  const [selected, setSelected] = useState<Professional>();
  const [name, setName] = useState("");
  const [mode, setMode] = useState<"create" | "edit">("create");
  const [pending, setPending] = useState(false);
  const pendingRef = useRef(false);
  const [error, setError] = useState<string>();
  const [message, setMessage] = useState<string>();
  const detailScope = useScope(selectedClinicId);
  useEffect(() => {
    detailScope.invalidate();
    setSelected(undefined);
    setName("");
    setMode("create");
    setError(undefined);
    setMessage(undefined);
  }, [selectedClinicId]); // eslint-disable-line react-hooks/exhaustive-deps
  async function select(item: Professional) {
    if (!selectedClinicId || pending) return;
    detailScope.invalidate();
    const valid = detailScope.begin();
    setError(undefined);
    try {
      const value = await getProfessional(selectedClinicId, item.professional_id);
      if (valid() && value.clinic_id === selectedClinicId) {
        setSelected(value);
        setName(value.name);
        setMode("create");
      }
    } catch (cause) {
      if (valid()) setError(errorText(cause));
    }
  }
  async function mutate(
    action: () => Promise<Professional>,
    success: string,
    clearAfterCreate = false,
  ) {
    if (pending || pendingRef.current) return;
    pendingRef.current = true;

    setPending(true);
    setError(undefined);
    setMessage(undefined);
    const valid = detailScope.begin();
    try {
      const value = await action();
      if (valid() && value.clinic_id === selectedClinicId) {
        if (clearAfterCreate) {
          setSelected(undefined);
          setName("");
          setMode("create");
        } else {
          setSelected(value);
          setName(value.name);
          setMode("create");
        }
        setMessage(success);
        await resource.load(resource.cursor);
      }
      onChanged?.();
    } catch (cause) {
      if (valid()) setError(errorText(cause));
    } finally {
      pendingRef.current = false;
      if (valid()) setPending(false);
    }
  }
  function save() {
    if (!selectedClinicId || !name.trim()) {
      setError("A professional name is required.");
      return;
    }
    if (mode === "edit" && selected)
      void mutate(
        () => renameProfessional(selectedClinicId, selected.professional_id, name.trim()),
        "Professional renamed.",
      );
    else
      void mutate(
        () => createProfessional(selectedClinicId, name.trim()),
        "Professional created.",
        true,
      );
  }
  return (
    <section className="management-view" aria-labelledby="professionals-title">
      <h3 id="professionals-title">Professionals</h3>
      <Notice error={resource.error ?? error} message={message} />
      {selected && (
        <dl>
          <dt>Selected professional</dt>
          <dd>
            {selected.name} · {selected.active ? "active" : "inactive"}
          </dd>
        </dl>
      )}
      {capabilities.manageProfessionals && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            save();
          }}
          className="management-form"
        >
          <p>{mode === "edit" ? "Rename professional" : "Create professional"}</p>
          <label>
            Name
            <input
              value={name}
              onChange={(event) => setName(event.target.value)}
              disabled={pending}
            />
          </label>
          <button type="submit" disabled={pending}>
            {mode === "edit" ? "Save name" : "Create professional"}
          </button>
          <button
            type="button"
            disabled={pending}
            onClick={() => {
              setMode("create");
              setSelected(undefined);
              setName("");
            }}
          >
            New / cancel
          </button>
        </form>
      )}
      {resource.loading ? (
        <p role="status">Loading professionals…</p>
      ) : (
        <ul className="management-list">
          {resource.items.map((item) => (
            <li key={item.professional_id}>
              <button type="button" onClick={() => void select(item)}>
                {item.name} ({item.active ? "active" : "inactive"})
              </button>
              {capabilities.manageProfessionals && (
                <>
                  <button
                    type="button"
                    disabled={pending}
                    onClick={() => {
                      setSelected(item);
                      setName(item.name);
                      setMode("edit");
                    }}
                  >
                    Rename
                  </button>
                  <button
                    type="button"
                    disabled={pending}
                    onClick={() => {
                      if (
                        window.confirm(`${item.active ? "Deactivate" : "Reactivate"} ${item.name}?`)
                      )
                        void mutate(
                          () =>
                            setProfessionalActive(
                              selectedClinicId!,
                              item.professional_id,
                              !item.active,
                            ),
                          `${item.active ? "Deactivated" : "Reactivated"}.`,
                        );
                    }}
                  >
                    {item.active ? "Deactivate" : "Reactivate"}
                  </button>
                </>
              )}
            </li>
          ))}
        </ul>
      )}
      {resource.nextCursor && (
        <button
          type="button"
          onClick={() => void resource.load(resource.nextCursor!)}
          disabled={resource.loading || pending}
        >
          Next page
        </button>
      )}
      {resource.error && (
        <button type="button" onClick={() => void resource.load(resource.cursor)}>
          Retry
        </button>
      )}
    </section>
  );
}

export function ServiceManagement({ onChanged }: { onChanged?: () => void }) {
  const { selectedClinicId, capabilities } = useOperationalClinic();
  const resource = useClinicResource(listServices);
  const scope = useScope(selectedClinicId);
  const [selected, setSelected] = useState<Service>();
  const [mode, setMode] = useState<"create" | "edit">("create");
  const [form, setForm] = useState({ name: "", duration_minutes: "", price_cents: "" });
  const [pending, setPending] = useState(false);
  const pendingRef = useRef(false);
  const [error, setError] = useState<string>();
  const [message, setMessage] = useState<string>();
  useEffect(() => {
    scope.invalidate();
    setSelected(undefined);
    setMode("create");
    setForm({ name: "", duration_minutes: "", price_cents: "" });
    setError(undefined);
    setMessage(undefined);
  }, [selectedClinicId]); // eslint-disable-line react-hooks/exhaustive-deps
  async function select(item: Service) {
    if (!selectedClinicId || pending) return;
    scope.invalidate();
    const valid = scope.begin();
    try {
      const value = await getService(selectedClinicId, item.service_id);
      if (valid() && value.clinic_id === selectedClinicId) {
        setSelected(value);
        setMode("edit");
        setForm({
          name: value.name,
          duration_minutes: String(value.duration_minutes),
          price_cents: String(value.price_cents),
        });
      }
    } catch (cause) {
      if (valid()) setError(errorText(cause));
    }
  }
  async function save() {
    if (
      pendingRef.current ||
      pending ||
      !selectedClinicId ||
      !form.name.trim() ||
      form.duration_minutes === "" ||
      form.price_cents === ""
    ) {
      setError("Name, duration and price are required.");
      return;
    }
    const duration = Number(form.duration_minutes);
    const price = Number(form.price_cents);
    const max = 2_147_483_647;
    if (
      !Number.isInteger(duration) ||
      duration <= 0 ||
      duration > max ||
      !Number.isInteger(price) ||
      price < 0 ||
      price > max
    ) {
      setError("Duration and price must be valid integer backend values; price may be zero.");
      return;
    }
    setPending(true);
    pendingRef.current = true;
    setError(undefined);
    setMessage(undefined);
    const valid = scope.begin();
    const input = { name: form.name.trim(), duration_minutes: duration, price_cents: price };
    try {
      const value =
        mode === "edit" && selected
          ? await updateService(selectedClinicId, selected.service_id, input)
          : await createService(selectedClinicId, input);
      if (valid() && value.clinic_id === selectedClinicId) {
        setSelected(value);
        setMode("edit");
        setForm({
          name: value.name,
          duration_minutes: String(value.duration_minutes),
          price_cents: String(value.price_cents),
        });
        setMessage(mode === "edit" ? "Servicio actualizado." : "Servicio creado.");
        await resource.load(resource.cursor);
      }
      onChanged?.();
    } catch (cause) {
      if (valid()) setError(errorText(cause));
    } finally {
      pendingRef.current = false;
      if (valid()) setPending(false);
    }
  }
  return (
    <section className="management-view" aria-labelledby="services-title">
      <h3 id="services-title">Servicios</h3>
      <Notice error={resource.error ?? error} message={message} />
      {capabilities.manageServices && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void save();
          }}
          className="management-form"
        >
          <p>{mode === "edit" ? "Editar servicio" : "Crear servicio"}</p>
          <label>
            Name
            <input
              value={form.name}
              onChange={(event) => setForm({ ...form, name: event.target.value })}
              disabled={pending}
            />
          </label>
          <label>
            Duration (minutes)
            <input
              type="number"
              step="1"
              min="1"
              value={form.duration_minutes}
              onChange={(event) => setForm({ ...form, duration_minutes: event.target.value })}
              disabled={pending}
            />
          </label>
          <label>
            Precio (centavos; se muestra en unidades monetarias)
            <input
              type="number"
              step="1"
              min="0"
              value={form.price_cents}
              onChange={(event) => setForm({ ...form, price_cents: event.target.value })}
              disabled={pending}
            />
          </label>
          <button type="submit" disabled={pending}>
            Guardar servicio
          </button>
          <button
            type="button"
            disabled={pending}
            onClick={() => {
              setMode("create");
              setSelected(undefined);
              setForm({ name: "", duration_minutes: "", price_cents: "" });
            }}
          >
            Nuevo / cancelar
          </button>
        </form>
      )}
      {resource.loading ? (
        <p role="status">Loading services…</p>
      ) : (
        <ul className="management-list">
          {resource.items.map((item) => (
            <li key={item.service_id}>
              <button type="button" onClick={() => void select(item)}>
                {item.name} · {item.duration_minutes} min · {displayPrice(item.price_cents)} ·{" "}
                {item.active ? "activo" : "inactivo"}
              </button>
              {capabilities.manageServices && (
                <button
                  type="button"
                  disabled={pending}
                  onClick={() => {
                    if (
                      window.confirm(`${item.active ? "Deactivate" : "Reactivate"} ${item.name}?`)
                    ) {
                      setPending(true);
                      pendingRef.current = true;
                      const valid = scope.begin();
                      void setServiceActive(selectedClinicId!, item.service_id, !item.active)
                        .then((value) => {
                          if (valid() && value.clinic_id === selectedClinicId) {
                            setSelected(value);
                            setMode("edit");
                            setForm({
                              name: value.name,
                              duration_minutes: String(value.duration_minutes),
                              price_cents: String(value.price_cents),
                            });
                            setMessage(
                              value.active ? "Servicio reactivado." : "Servicio desactivado.",
                            );
                            void resource.load(resource.cursor);
                          }
                          onChanged?.();
                        })
                        .catch((cause) => {
                          if (valid()) setError(errorText(cause));
                        })
                        .finally(() => {
                          pendingRef.current = false;
                          if (valid()) setPending(false);
                        });
                    }
                  }}
                >
                  {item.active ? "Desactivar" : "Reactivar"}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      {resource.nextCursor && (
        <button
          type="button"
          onClick={() => void resource.load(resource.nextCursor!)}
          disabled={resource.loading || pending}
        >
          Next page
        </button>
      )}
      {resource.error && (
        <button type="button" onClick={() => void resource.load(resource.cursor)}>
          Retry
        </button>
      )}
    </section>
  );
}

export function OwnServicesManagement() {
  const { selectedClinicId, professionalId, capabilities } = useOperationalClinic();
  const resource = useClinicResource(listMyProfessionalServices);
  useEffect(() => {
    resource.scope.invalidate();
    void resource.load();
  }, [selectedClinicId, professionalId]); // eslint-disable-line react-hooks/exhaustive-deps
  if (!capabilities.readOwnServices) return null;
  return (
    <section className="management-view" aria-labelledby="own-services-title">
      <h3 id="own-services-title">Mis servicios</h3>
      <Notice error={resource.error} />
      {resource.loading ? (
        <p role="status">Cargando tus servicios…</p>
      ) : resource.items.length === 0 ? (
        <p role="status">No tenés servicios asociados en esta clínica.</p>
      ) : (
        <ul className="management-list">
          {resource.items.map((item) => (
            <li key={item.service_id}>
              {item.name} · {item.duration_minutes} min · {displayPrice(item.price_cents)} ·{" "}
              {item.active ? "activo" : "inactivo"}
            </li>
          ))}
        </ul>
      )}
      {resource.nextCursor && (
        <button type="button" onClick={() => void resource.load(resource.nextCursor!)}>
          Next page
        </button>
      )}
    </section>
  );
}

async function loadAll<T>(loader: Loader<T>, clinicId: string, valid: () => boolean): Promise<T[]> {
  const result: T[] = [];
  const seen = new Set<string>();
  let cursor: string | undefined;
  for (;;) {
    const page = await loader(clinicId, cursor);
    if (!valid()) return result;
    result.push(...page.items);
    if (!page.next_cursor) return result;
    if (seen.has(page.next_cursor)) throw new Error("Pagination returned a repeated cursor.");
    seen.add(page.next_cursor);
    cursor = page.next_cursor;
  }
  return result;
}

export function AssociationManagement({ onChanged }: { onChanged?: () => void }) {
  const { selectedClinicId, capabilities } = useOperationalClinic();
  const scope = useScope(selectedClinicId);
  const professionalRelationGeneration = useRef(0);
  const serviceRelationGeneration = useRef(0);
  const [professionals, setProfessionals] = useState<Professional[]>([]);
  const [services, setServices] = useState<Service[]>([]);
  const [professionalId, setProfessionalId] = useState("");
  const [serviceId, setServiceId] = useState("");
  const [assignedServices, setAssignedServices] = useState<string[]>([]);
  const [assignedProfessionals, setAssignedProfessionals] = useState<string[]>([]);
  const [loading, setLoading] = useState(false);
  const [pending, setPending] = useState(false);
  const pendingRef = useRef(false);
  const [error, setError] = useState<string>();
  const [message, setMessage] = useState<string>();
  const refresh = useCallback(
    async (nextProfessional = professionalId, nextService = serviceId) => {
      if (!selectedClinicId) return;
      const valid = scope.begin();
      setLoading(true);
      setError(undefined);
      try {
        const [pros, svcs] = await Promise.all([
          loadAll(listProfessionals, selectedClinicId, valid),
          loadAll(listServices, selectedClinicId, valid),
        ]);
        if (!valid()) return;
        setProfessionals(pros);
        setServices(svcs);
        if (nextProfessional) {
          const all = await loadAll(
            (id, cursor) => listProfessionalServices(id, nextProfessional, cursor),
            selectedClinicId,
            valid,
          );
          if (valid()) setAssignedServices(all);
        }
        if (nextService) {
          const all = await loadAll(
            (id, cursor) => listServiceProfessionals(id, nextService, cursor),
            selectedClinicId,
            valid,
          );
          if (valid()) setAssignedProfessionals(all);
        }
      } catch (cause) {
        if (valid()) setError(errorText(cause));
      } finally {
        if (valid()) setLoading(false);
      }
    },
    [professionalId, scope, selectedClinicId, serviceId],
  );
  useEffect(() => {
    scope.invalidate();
    professionalRelationGeneration.current += 1;
    serviceRelationGeneration.current += 1;
    setProfessionals([]);
    setServices([]);
    setProfessionalId("");
    setServiceId("");
    setAssignedServices([]);
    setAssignedProfessionals([]);
    void refresh("", ""); /* clinic is the isolation boundary */
  }, [selectedClinicId]); // eslint-disable-line react-hooks/exhaustive-deps
  async function chooseProfessional(id: string) {
    const relationRequest = ++professionalRelationGeneration.current;
    setProfessionalId(id);
    setAssignedServices([]);
    if (id && selectedClinicId) {
      const valid = scope.begin();
      const relationValid = () =>
        relationRequest === professionalRelationGeneration.current && valid();
      try {
        const all = await loadAll(
          (clinic, cursor) => listProfessionalServices(clinic, id, cursor),
          selectedClinicId,
          relationValid,
        );
        if (relationValid()) setAssignedServices(all);
      } catch (cause) {
        if (relationValid()) setError(errorText(cause));
      }
    }
  }
  async function chooseService(id: string) {
    const relationRequest = ++serviceRelationGeneration.current;
    setServiceId(id);
    setAssignedProfessionals([]);
    if (id && selectedClinicId) {
      const valid = scope.begin();
      const relationValid = () => relationRequest === serviceRelationGeneration.current && valid();
      try {
        const all = await loadAll(
          (clinic, cursor) => listServiceProfessionals(clinic, id, cursor),
          selectedClinicId,
          relationValid,
        );
        if (relationValid()) setAssignedProfessionals(all);
      } catch (cause) {
        if (relationValid()) setError(errorText(cause));
      }
    }
  }
  async function change(assigned: boolean) {
    if (pending || pendingRef.current || !selectedClinicId || !professionalId || !serviceId) return;
    setPending(true);
    pendingRef.current = true;
    setError(undefined);
    const clinic = selectedClinicId;
    try {
      await setProfessionalService(clinic, professionalId, serviceId, assigned);
      await refresh(professionalId, serviceId);
      if (scope.current()) setMessage(assigned ? "Association assigned." : "Association removed.");
      onChanged?.();
    } catch (cause) {
      if (scope.current()) setError(errorText(cause));
    } finally {
      pendingRef.current = false;
      if (scope.current()) setPending(false);
    }
  }
  const professional = professionals.find((item) => item.professional_id === professionalId);
  const service = services.find((item) => item.service_id === serviceId);
  const isAssigned =
    assignedServices.includes(serviceId) || assignedProfessionals.includes(professionalId);
  return (
    <section className="management-view" aria-labelledby="associations-title">
      <h3 id="associations-title">Professional-service associations</h3>
      <Notice error={error} message={message} />
      {!capabilities.readAssociations ? (
        <p>You are not authorized to manage associations.</p>
      ) : loading ? (
        <p role="status">Loading associations…</p>
      ) : (
        <>
          <label>
            Professional
            <select
              value={professionalId}
              onChange={(event) => void chooseProfessional(event.target.value)}
            >
              <option value="">Select a professional</option>
              {professionals.map((item) => (
                <option key={item.professional_id} value={item.professional_id}>
                  {item.name} ({item.active ? "active" : "inactive"})
                </option>
              ))}
            </select>
          </label>
          <label>
            Service
            <select value={serviceId} onChange={(event) => void chooseService(event.target.value)}>
              <option value="">Select a service</option>
              {services.map((item) => (
                <option key={item.service_id} value={item.service_id}>
                  {item.name} ({item.active ? "active" : "inactive"})
                </option>
              ))}
            </select>
          </label>
          <p>
            Assigned services:{" "}
            {assignedServices
              .map((id) => services.find((item) => item.service_id === id)?.name ?? id)
              .join(", ") || "none"}
          </p>
          <p>
            Assigned professionals:{" "}
            {assignedProfessionals
              .map((id) => professionals.find((item) => item.professional_id === id)?.name ?? id)
              .join(", ") || "none"}
          </p>
          <p>
            {professional && service
              ? isAssigned
                ? "Selected pair is assigned."
                : "Selected pair is not assigned."
              : "Select both resources to inspect a pair."}
          </p>
          {capabilities.manageAssociations && (
            <>
              <button
                type="button"
                disabled={
                  pending ||
                  !professional ||
                  !service ||
                  isAssigned ||
                  !professional.active ||
                  !service.active
                }
                onClick={() => void change(true)}
              >
                Assign
              </button>
              <button
                type="button"
                disabled={pending || !professional || !service || !isAssigned}
                onClick={() => void change(false)}
              >
                Remove
              </button>
            </>
          )}
        </>
      )}
    </section>
  );
}
