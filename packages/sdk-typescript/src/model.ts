// Stable public SDK names. Shape definitions come from the Rust output schema.
import type * as S from './model.generated.js';

export interface DimSpan extends S.SchemaSourceSpan {}
export type DimIcon = S.SchemaIcon;
export type DimBackground = S.SchemaBackground;
export interface DimTech extends S.SchemaTech {}
export interface DimTag extends S.SchemaTag {}
export interface DimScope extends S.SchemaScope {}
export interface DimRoot extends S.SchemaRoot {}
export interface DimStyle extends S.SchemaStyle {}
export interface DimConfig extends S.SchemaConfig {}
export type DimPrimitive = S.SchemaPrimitive;
export type DimType = S.SchemaTypeRef;
export interface DimSource extends S.SchemaSource {}
export interface DimVerification extends S.SchemaVerification {}
export interface DimBase extends S.SchemaPerson {}
export type DimParadigm = S.SchemaParadigm;
export type DimContainerRole = S.SchemaContainerRole;
export interface DimAuth extends S.SchemaAuth {}
export interface DimRate extends S.SchemaRate {}
export interface DimPerson extends Extract<S.SchemaElement, { kind: 'person' }> {}
export interface DimSystem extends Extract<S.SchemaElement, { kind: 'system' }> {}
export interface DimContainer extends Extract<S.SchemaElement, { kind: 'container' }> {}
export interface DimComponent extends Extract<S.SchemaElement, { kind: 'component' }> {}
export interface DimParam extends S.SchemaParam {}
export interface DimNamedParam extends S.SchemaNamedParam {}
export interface DimTyped extends S.SchemaReturns {}
export interface DimHttp extends S.SchemaHttp { protocol: 'http' }
// Keep the existing public input API for callers whose status codes are
// strings. The generated compiler output still enumerates the valid codes.
export interface DimGrpc extends Omit<S.SchemaGrpc, 'throws'> {
	protocol: 'grpc';
	throws?: Array<Omit<S.SchemaGrpcThrows, 'code'> & { code: string }>;
}
export interface DimGraphql extends S.SchemaGraphql { protocol: 'graphql' }
export interface DimEvent extends S.SchemaEvent { protocol: 'event' }
type Endpoint = Extract<S.SchemaElement, { kind: 'endpoint' }>;
export type DimEndpoint = Exclude<Endpoint, { protocol: 'grpc' }>
	| (Omit<Extract<Endpoint, { protocol: 'grpc' }>, keyof DimGrpc> & DimGrpc);
export type DimVisibility = S.SchemaVisibility;
export interface DimField extends S.SchemaField {}
export interface DimVariant extends S.SchemaVariant {}
type CodeFields<T> = T extends unknown ? Omit<T, keyof DimBase> : never;
export type DimCodeForm = CodeFields<S.SchemaCode>;
export type DimCode = Extract<S.SchemaElement, { kind: 'code' }>;
export type DimElement = Exclude<S.SchemaElement, { kind: 'endpoint' }> | DimEndpoint;
export type DimOp = S.SchemaOp;
export interface DimData extends S.SchemaDataFlow {}
export interface DimRuntime extends S.SchemaRuntime {}
export interface DimRelation extends S.SchemaRelation {}
export interface DimBranch extends S.SchemaBranch {}
export type DimFlowItem = S.SchemaFlowItem;
export interface DimFlow extends S.SchemaFlow {}
export type DimDeploymentElement = S.SchemaDeploymentElement;
export interface DimEnvironment extends S.SchemaEnvironment {}
export interface DimSpans extends S.SchemaSpans {}
export type DimSelector = S.SchemaSelector;
export type DimRule = S.SchemaRule;
export interface DimArchitecture extends S.SchemaArchitecture {}
export interface DimModel extends Omit<S.SchemaModel, 'elements'> { elements: DimElement[] }
