/* eslint-disable react-hooks/set-state-in-effect */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  ApiError,
  getManagementClinic,
  getOwnProfessional,
  listMyMemberships,
} from "../api/client";
import type { ClinicMembership, ManagementClinic } from "../api/client";
import { useAuth } from "../auth/AuthProvider";
import { deriveCapabilities, effectiveRoles } from "./capabilities";
import type { OperationalCapabilities } from "./capabilities";

export interface OperationalClinicContextValue {
  memberships: ClinicMembership[];
  selectedClinicId?: string;
  selectedMembership?: ClinicMembership;
  clinic?: ManagementClinic;
  professionalId?: string | null;
  professionalName?: string | null;
  clinicNames: Record<string, string>;
  capabilities: OperationalCapabilities;
  roles: string[];
  loading: boolean;
  error?: string;
  professionalError?: string;
  refresh(): void;
  selectClinic(clinicId: string): void;
}

const OperationalClinicContext = createContext<OperationalClinicContextValue | undefined>(
  undefined,
);

export function OperationalClinicProvider({ children }: { children: React.ReactNode }) {
  const auth = useAuth();
  const { status: authStatus, userId: authUserId, getToken } = auth;
  const generation = useRef(0);
  const clinicRequest = useRef(0);
  const [memberships, setMemberships] = useState<ClinicMembership[]>([]);
  const [selectedClinicId, setSelectedClinicId] = useState<string>();
  const [clinic, setClinic] = useState<ManagementClinic>();
  const [professionalId, setProfessionalId] = useState<string | null>();
  const [professionalName, setProfessionalName] = useState<string | null>();
  const [clinicNames, setClinicNames] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();
  const [professionalError, setProfessionalError] = useState<string>();
  const [refreshVersion, setRefreshVersion] = useState(0);
  const [loadedIdentity, setLoadedIdentity] = useState<string>();
  const blockedClinicRef = useRef<string | undefined>(undefined);
  const identityRef = useRef<string | undefined>(undefined);
  const initializedIdentityRef = useRef<string | undefined>(undefined);
  const selectionGeneration = useRef(0);
  const preserveSelectionRef = useRef(false);
  const selectedClinicRef = useRef<string | undefined>(undefined);
  useEffect(() => {
    selectedClinicRef.current = selectedClinicId;
  }, [selectedClinicId]);

  useEffect(() => {
    const current = ++generation.current;
    clinicRequest.current += 1;
    const preserveSelection = preserveSelectionRef.current;
    preserveSelectionRef.current = false;
    if (!preserveSelection) {
      selectionGeneration.current += 1;
      setMemberships([]);
      setSelectedClinicId(undefined);
      setClinic(undefined);
      setProfessionalId(undefined);
      setProfessionalName(undefined);
      setClinicNames({});
      setProfessionalError(undefined);
      setLoadedIdentity(undefined);
    }
    const identityChanged = initializedIdentityRef.current !== authUserId;
    if (identityChanged || authStatus !== "authenticated") setError(undefined);
    if (identityChanged || authStatus !== "authenticated") blockedClinicRef.current = undefined;
    initializedIdentityRef.current = authUserId;
    identityRef.current = authUserId;
    if (authStatus !== "authenticated") {
      setLoading(false);
      return;
    }
    setLoading(true);
    void (getToken?.() ?? Promise.resolve(undefined))
      .then((token) => (token ? Promise.resolve().then(() => listMyMemberships()) : []))
      .then((items) => {
        if (current !== generation.current) return;
        const active = items.filter((item) => item.status === "active");
        setMemberships(active);
        if (!authUserId) return;
        setLoadedIdentity(authUserId);
        const previous = selectedClinicRef.current;
        const retained =
          previous && active.some((item) => item.clinic_id === previous)
            ? previous
            : active.length === 1 && active[0].clinic_id !== blockedClinicRef.current
              ? active[0].clinic_id
              : undefined;
        setSelectedClinicId(retained);
        if (!retained) {
          setClinic(undefined);
          setProfessionalId(undefined);
          setProfessionalName(undefined);
        }
      })
      .catch((cause) => {
        if (current === generation.current) setError(safeError(cause));
      })
      .finally(() => {
        if (current === generation.current) setLoading(false);
      });
    return () => {
      generation.current += 1;
      clinicRequest.current += 1;
    };
  }, [authStatus, authUserId, getToken, refreshVersion]);

  const refresh = useCallback(() => {
    preserveSelectionRef.current = true;
    blockedClinicRef.current = undefined;
    setError(undefined);
    setRefreshVersion((version) => version + 1);
  }, []);

  const callbackSelectionGeneration = selectionGeneration.current;
  const selectClinic = useCallback(
    (clinicId: string) => {
      if (identityRef.current !== authUserId) return;
      if (selectionGeneration.current !== callbackSelectionGeneration) return;
      if (clinicId && !memberships.some((membership) => membership.clinic_id === clinicId)) return;
      if (clinicId === selectedClinicId && clinic) return;
      selectionGeneration.current += 1;
      clinicRequest.current += 1;
      setSelectedClinicId(clinicId || undefined);
      setClinic(undefined);
      setProfessionalId(undefined);
      setProfessionalName(undefined);
      setProfessionalError(undefined);
      setError(undefined);
    },
    [authUserId, callbackSelectionGeneration, clinic, memberships, selectedClinicId],
  );
  const identityIsCurrent = authStatus === "authenticated" && loadedIdentity === authUserId;
  const visibleMemberships = useMemo(
    () => (identityIsCurrent ? memberships : []),
    [identityIsCurrent, memberships],
  );
  const visibleClinicId = identityIsCurrent ? selectedClinicId : undefined;
  const selectedMembership = visibleMemberships.find((item) => item.clinic_id === visibleClinicId);
  const capability = useMemo(
    () => deriveCapabilities(clinic ? selectedMembership : undefined),
    [clinic, selectedMembership],
  );
  const roles = clinic ? effectiveRoles(selectedMembership) : [];

  useEffect(() => {
    if (!visibleClinicId || !selectedMembership) return;
    const current = generation.current;
    const request = ++clinicRequest.current;
    setClinic(undefined);
    setProfessionalId(undefined);
    setProfessionalError(undefined);
    setError(undefined);
    setLoading(true);
    void getManagementClinic(visibleClinicId)
      .then((nextClinic) => {
        if (current !== generation.current || request !== clinicRequest.current) return;
        setClinic(nextClinic);
        setClinicNames((currentNames) => ({
          ...currentNames,
          [nextClinic.id]: nextClinic.name,
        }));
      })
      .catch((cause) => {
        if (current !== generation.current || request !== clinicRequest.current) return;
        setClinic(undefined);
        setError(safeError(cause));
        if (cause instanceof ApiError && (cause.status === 403 || cause.status === 404)) {
          setSelectedClinicId(undefined);
          blockedClinicRef.current = visibleClinicId;
          generation.current += 1;
          clinicRequest.current += 1;
          setLoadedIdentity(undefined);
          setMemberships([]);
          setRefreshVersion((version) => version + 1);
        }
      })
      .finally(() => {
        if (current === generation.current && request === clinicRequest.current) setLoading(false);
      });
    if (selectedMembership.roles.includes("professional")) {
      void getOwnProfessional(visibleClinicId)
        .then((ownProfessional) => {
          if (current !== generation.current || request !== clinicRequest.current) return;
          if (ownProfessional.clinic_id !== visibleClinicId) {
            throw new Error("La vinculación profesional no coincide con la clínica seleccionada.");
          }
          if (ownProfessional.professional_id && !ownProfessional.professional_name) {
            throw new Error("La respuesta profesional no contiene un nombre verificable.");
          }
          setProfessionalId(ownProfessional.professional_id);
          setProfessionalName(ownProfessional.professional_name);
        })
        .catch((cause) => {
          if (current !== generation.current || request !== clinicRequest.current) return;
          setProfessionalId(undefined);
          setProfessionalError(safeError(cause));
        });
    }
  }, [refresh, selectedMembership, visibleClinicId]);

  useEffect(() => {
    if (!identityIsCurrent || visibleMemberships.length === 0) return;
    const current = generation.current;
    const missing = visibleMemberships.filter(
      (membership) => membership.clinic_id !== visibleClinicId,
    );
    if (missing.length === 0) return;
    void Promise.allSettled(
      missing.map((membership) => getManagementClinic(membership.clinic_id)),
    ).then((results) => {
      if (current !== generation.current) return;
      setClinicNames((currentNames) => {
        const next = { ...currentNames };
        results.forEach((result, index) => {
          if (result.status === "fulfilled") next[missing[index].clinic_id] = result.value.name;
        });
        return next;
      });
    });
  }, [identityIsCurrent, visibleClinicId, visibleMemberships]);

  return (
    <OperationalClinicContext.Provider
      value={{
        memberships: visibleMemberships,
        selectedClinicId: visibleClinicId,
        selectedMembership,
        clinic,
        professionalId,
        professionalName,
        clinicNames,
        capabilities: capability,
        roles,
        loading,
        error,
        professionalError,
        refresh,
        selectClinic,
      }}
    >
      {children}
    </OperationalClinicContext.Provider>
  );
}

export function useOperationalClinic(): OperationalClinicContextValue {
  const value = useContext(OperationalClinicContext);
  if (!value) throw new Error("useOperationalClinic must be used inside OperationalClinicProvider");
  return value;
}

function safeError(cause: unknown): string {
  if (cause instanceof ApiError && (cause.status === 403 || cause.status === 404))
    return "Ya no tenés acceso operativo a esta clínica.";
  return "No se pudo cargar el contexto operativo.";
}
