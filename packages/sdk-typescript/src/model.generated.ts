// Generated from dim-core/model.schema.json by scripts/generate-model.mjs.

export type SchemaConfig = {
	techs: Array<SchemaTech>;
	tags: Array<SchemaTag>;
	scopes: Array<SchemaScope>;
	roots: Array<SchemaRoot>;
	styles: Array<SchemaStyle>;
	lint?: Record<string, SchemaLintLevel>;
};

export type SchemaTech = {
	id: string;
	name: string;
	version?: string;
	url?: string;
	description?: string;
};

export type SchemaTag = {
	id: string;
	name: string;
	description?: string;
};

export type SchemaScope = {
	id: string;
	value: string;
};

export type SchemaRoot = {
	id: string;
	repo: string;
	branch: string;
};

export type SchemaStyle = {
	selector: SchemaStyleSelector;
	icon?: SchemaIcon;
	background?: SchemaBackground;
};

export type SchemaStyleSelector = (
	| {
	kind: string;
}
	| {
	role: string;
}
	| {
	tag: string;
}
);

export type SchemaIcon = "user" | "users" | "browser" | "mobile" | "desktop" | "server" | "api" | "database" | "queue" | "storage" | "cache" | "cloud" | "lock" | "key" | "mail" | "payment" | "cart" | "search" | "chart" | "file" | "folder" | "gear" | "bell" | "globe";

export type SchemaBackground = "neutral" | "accent" | "info" | "success" | "warning" | "danger" | "blue" | "green" | "purple" | "orange" | "pink" | "teal";

export type SchemaLintLevel = "off" | "warn" | "error";

export type SchemaArchitecture = {
	groups: Record<string, SchemaGroup>;
	views: Record<string, SchemaView>;
	decisions: Record<string, SchemaDecision>;
	rules: Record<string, SchemaRule>;
};

export type SchemaGroup = {
	name: string;
	members: Array<string>;
};

export type SchemaView = {
	name: string;
	focus: Array<string>;
	dependencies: boolean;
	hideExternal: boolean;
	depth?: "system" | "container" | "component" | "code";
};

export type SchemaDecision = {
	name: string;
	status: "proposed" | "accepted" | "deprecated" | "rejected" | "superseded";
	affects: Array<string>;
	context: string;
	consequence: string;
	date?: string;
};

export type SchemaRule = (
	| {
	kind: "deny";
	from: SchemaSelector;
	to: SchemaSelector;
	except?: SchemaSelector;
	op?: SchemaOp;
	message: string;
}
	| {
	kind: "acyclic";
	message: string;
}
);

export type SchemaSelector = (
	| "any"
	| {
	role: SchemaContainerRole;
}
	| {
	group: string;
}
	| {
	path: string;
}
);

export type SchemaContainerRole = "app" | "service" | "database" | "queue" | "storage" | "cache";

export type SchemaOp = "use" | "call" | "read" | "write" | "publish" | "subscribe" | "inherits" | "implements" | "owns" | "refers";

export type SchemaElement = (
	| SchemaPerson & {
	kind: "person";
}
	| SchemaSystem & {
	kind: "system";
}
	| SchemaContainer & {
	kind: "container";
}
	| SchemaComponent & {
	kind: "component";
}
	| SchemaEndpoint & {
	kind: "endpoint";
}
	| SchemaCode & {
	kind: "code";
}
);

export type SchemaSource = {
	/** Root yang berlaku, sudah diwarisi dari leluhur. */
	root: string;
	path: string;
	line?: number;
};

export type SchemaVerification = {
	/** Lean file relative to the entry directory. Never opened by the compiler. */
	lean: string;
};

export type SchemaPerson = {
	/** Path penuh. */
	id: string;
	parent?: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	source?: SchemaSource;
	verify?: SchemaVerification;
	meta?: Record<string, unknown>;
};

export type SchemaSystem = {
	/** Path penuh. */
	id: string;
	parent?: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	source?: SchemaSource;
	verify?: SchemaVerification;
	meta?: Record<string, unknown>;
	external?: boolean;
};

export type SchemaParadigm = "procedural" | "functional" | "oop";

export type SchemaAuth = {
	scheme: SchemaAuthScheme;
	/** Id `scope` dari `dim.config`. */
	scopes?: Array<string>;
};

export type SchemaAuthScheme = "none" | "bearer" | "cookie" | "basic" | "apiKey";

export type SchemaRate = {
	key: SchemaRateKey;
	limit: number;
	/** Durasi seperti ditulis, mis. `"1m"`. */
	per: string;
	/** Durasi yang sama dalam milidetik. */
	perMs: number;
};

export type SchemaRateKey = "ip" | "user" | "session" | "apiKey";

export type SchemaContainer = {
	/** Path penuh. */
	id: string;
	parent?: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	source?: SchemaSource;
	verify?: SchemaVerification;
	meta?: Record<string, unknown>;
	role: SchemaContainerRole;
	paradigms?: Array<SchemaParadigm>;
	techs?: Array<string>;
	/** Benar kalau ditulis `external` atau berada di sistem eksternal. */
	external?: boolean;
	prefix?: string;
	auth?: SchemaAuth;
	rates?: Array<SchemaRate>;
};

export type SchemaComponent = {
	/** Path penuh. */
	id: string;
	parent?: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	source?: SchemaSource;
	verify?: SchemaVerification;
	meta?: Record<string, unknown>;
	paradigms?: Array<SchemaParadigm>;
	techs?: Array<string>;
	prefix?: string;
	auth?: SchemaAuth;
	rates?: Array<SchemaRate>;
};

export type SchemaHttpMethod = "get" | "post" | "put" | "patch" | "delete" | "head" | "options";

export type SchemaParam = {
	id: string;
	type: SchemaTypeRef;
	description?: string;
};

export type SchemaTypeRef = (
	| {
	primitive: SchemaPrimitive;
}
	| {
	ref: string;
}
	| {
	list: SchemaTypeRef;
}
	| {
	optional: SchemaTypeRef;
}
	| {
	map: SchemaMapType;
}
);

export type SchemaPrimitive = "string" | "int" | "float" | "decimal" | "bool" | "bytes" | "date" | "datetime" | "duration" | "uuid" | "url";

export type SchemaMapType = {
	key: SchemaTypeRef;
	value: SchemaTypeRef;
};

export type SchemaNamedParam = {
	name: string;
	type: SchemaTypeRef;
	description?: string;
};

export type SchemaHttpReturns = {
	status: number;
	type?: SchemaTypeRef;
	description?: string;
};

export type SchemaHttpThrows = {
	status: number;
	type: SchemaTypeRef;
	description?: string;
};

export type SchemaSets = {
	target: SchemaSetsTarget;
	name: string;
	description?: string;
};

export type SchemaSetsTarget = "cookie" | "header";

export type SchemaHttp = {
	method: SchemaHttpMethod;
	path: string;
	/** `prefix` semua leluhur digabung dari luar ke dalam, lalu `path`. */
	fullPath: string;
	params?: Array<SchemaParam>;
	queries?: Array<SchemaParam>;
	headers?: Array<SchemaNamedParam>;
	cookies?: Array<SchemaNamedParam>;
	body?: SchemaTypeRef;
	returns: SchemaHttpReturns;
	throws?: Array<SchemaHttpThrows>;
	sets?: Array<SchemaSets>;
};

export type SchemaGrpcStream = "client" | "server" | "bidi";

export type SchemaGrpcThrows = {
	code: SchemaGrpcCode;
	type: SchemaTypeRef;
	description?: string;
};

export type SchemaGrpcCode = "cancelled" | "unknown" | "invalidArgument" | "deadlineExceeded" | "notFound" | "alreadyExists" | "permissionDenied" | "resourceExhausted" | "failedPrecondition" | "aborted" | "outOfRange" | "unimplemented" | "internal" | "unavailable" | "dataLoss" | "unauthenticated";

export type SchemaGrpc = {
	service: string;
	rpc: string;
	request: SchemaTypeRef;
	returns: SchemaTypeRef;
	stream?: SchemaGrpcStream;
	throws?: Array<SchemaGrpcThrows>;
};

export type SchemaGraphqlOperation = "query" | "mutation" | "subscription";

export type SchemaThrows = {
	type: SchemaTypeRef;
	description?: string;
};

export type SchemaGraphql = {
	operation: SchemaGraphqlOperation;
	field: string;
	params?: Array<SchemaParam>;
	returns: SchemaTypeRef;
	throws?: Array<SchemaThrows>;
};

export type SchemaEvent = {
	event: string;
	/** Path penuh ke container ber-`role queue`. */
	queue: string;
	payload: SchemaTypeRef;
};

export type SchemaEndpoint = {
	/** Path penuh. */
	id: string;
	parent?: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	source?: SchemaSource;
	verify?: SchemaVerification;
	meta?: Record<string, unknown>;
	/** Path penuh ke `function` atau `method`. */
	handler?: string;
	/** `auth` yang berlaku setelah pewarisan. */
	auth?: SchemaAuth;
	/** `rate` yang berlaku setelah pewarisan per key. */
	rates?: Array<SchemaRate>;
} & (
	| SchemaHttp & {
	protocol: "http";
}
	| SchemaGrpc & {
	protocol: "grpc";
}
	| SchemaGraphql & {
	protocol: "graphql";
}
	| SchemaEvent & {
	protocol: "event";
}
);

export type SchemaModule = object;

export type SchemaReturns = {
	type: SchemaTypeRef;
	description?: string;
};

export type SchemaFunction = {
	async?: boolean;
	pure?: boolean;
	effects?: boolean;
	params?: Array<SchemaParam>;
	returns?: SchemaReturns;
	throws?: Array<SchemaThrows>;
};

export type SchemaVisibility = "public" | "private" | "protected" | "internal";

export type SchemaField = {
	meta?: Record<string, unknown>;
	id: string;
	type: SchemaTypeRef;
	description?: string;
};

export type SchemaClass = {
	visibility?: SchemaVisibility;
	abstract?: boolean;
	fields?: Array<SchemaField>;
};

export type SchemaInterface = {
	visibility?: SchemaVisibility;
};

export type SchemaMethod = {
	async?: boolean;
	visibility?: SchemaVisibility;
	static?: boolean;
	abstract?: boolean;
	params?: Array<SchemaParam>;
	returns?: SchemaReturns;
	throws?: Array<SchemaThrows>;
};

export type SchemaConstructor = {
	visibility?: SchemaVisibility;
	params?: Array<SchemaParam>;
	throws?: Array<SchemaThrows>;
};

export type SchemaRecord = {
	fields?: Array<SchemaField>;
};

export type SchemaVariant = {
	id: string;
	type?: SchemaTypeRef;
	description?: string;
};

export type SchemaEnum = {
	variants: Array<SchemaVariant>;
};

export type SchemaUnion = {
	variants: Array<SchemaVariant>;
};

export type SchemaAlias = {
	type: SchemaTypeRef;
};

export type SchemaCode = {
	/** Path penuh. */
	id: string;
	parent?: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	source?: SchemaSource;
	verify?: SchemaVerification;
	meta?: Record<string, unknown>;
} & (
	| SchemaModule & {
	form: "module";
}
	| SchemaFunction & {
	form: "function";
}
	| SchemaClass & {
	form: "class";
}
	| SchemaInterface & {
	form: "interface";
}
	| SchemaMethod & {
	form: "method";
}
	| SchemaConstructor & {
	form: "constructor";
}
	| SchemaRecord & {
	form: "record";
}
	| SchemaEnum & {
	form: "enum";
}
	| SchemaUnion & {
	form: "union";
}
	| SchemaAlias & {
	form: "alias";
}
);

export type SchemaRelation = {
	id: string;
	from: string;
	to: string;
	op: SchemaOp;
	category: SchemaCategory;
	runtime?: SchemaRuntime;
	/** Hanya kalau ditulis; label turunan dihitung konsumen (SPEC §9.6). */
	label?: string;
	data?: Array<SchemaDataFlow>;
	techs?: Array<string>;
	description?: string;
	tags?: Array<string>;
	meta?: Record<string, unknown>;
};

export type SchemaCategory = "interaction" | "structure";

export type SchemaRuntime = {
	timeoutMs?: number;
	retry?: number;
	backoff?: SchemaBackoff;
	idempotent?: boolean;
	delivery?: SchemaDelivery;
	ordering?: SchemaOrdering;
	retentionMs?: number;
	deadLetter?: string;
	consumerGroup?: string;
};

export type SchemaBackoff = "fixed" | "linear" | "exponential";

export type SchemaDelivery = "atMostOnce" | "atLeastOnce" | "exactlyOnce";

export type SchemaOrdering = "unordered" | "fifo" | "perKey";

export type SchemaDataFlow = {
	dir: SchemaDir;
	type: SchemaTypeRef;
	/** Diambil dari kontrak endpoint, bukan ditulis di relasi (SPEC §10.8). */
	derived?: boolean;
};

export type SchemaDir = "push" | "pull";

export type SchemaFlow = {
	id: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	meta?: Record<string, unknown>;
	steps: Array<SchemaFlowItem>;
};

export type SchemaFlowItem = (
	| SchemaFlowStep & {
	kind: "step";
}
	| SchemaOptBlock & {
	kind: "opt";
}
	| SchemaBranches & {
	kind: "alt";
}
	| SchemaBranches & {
	kind: "par";
}
);

export type SchemaFlowStep = {
	/** Id relasi. */
	relation: string;
	/** Nomor di model penuh (SPEC §12.3), mis. `"4a.2b.1"`. */
	number: string;
	note?: string;
};

export type SchemaBranch = {
	id: string;
	label: string;
	letter: string;
	steps: Array<SchemaFlowItem>;
};

export type SchemaOptBlock = {
	number: string;
	branch: SchemaBranch;
};

export type SchemaBranches = {
	number: string;
	branches: Array<SchemaBranch>;
};

export type SchemaEnvironment = {
	id: string;
	name: string;
	description?: string;
	tags?: Array<string>;
	meta?: Record<string, unknown>;
	elements?: Array<SchemaDeploymentElement>;
	/** Relasi infra (SPEC §13.5); `from` dan `to` adalah path di dalam environment. */
	relations?: Array<SchemaRelation>;
	/** Path penuh container yang di-`omit`. */
	omitted?: Array<string>;
};

export type SchemaDeploymentElement = (
	| SchemaDeployNode & {
	kind: "node";
}
	| SchemaInfra & {
	kind: "infra";
}
	| SchemaDeploy & {
	kind: "deploy";
}
);

export type SchemaDeployNode = {
	/** Path di dalam environment, mis. `"aws.cluster"`. */
	id: string;
	parent?: string;
	name: string;
	description?: string;
	techs?: Array<string>;
	tags?: Array<string>;
	meta?: Record<string, unknown>;
};

export type SchemaInfraRole = "loadBalancer" | "cdn" | "dns" | "firewall" | "apiGateway";

export type SchemaInfra = {
	id: string;
	parent: string;
	name: string;
	role: SchemaInfraRole;
	description?: string;
	techs?: Array<string>;
	tags?: Array<string>;
	meta?: Record<string, unknown>;
};

export type SchemaDeploy = {
	id: string;
	parent: string;
	/** Path penuh container. */
	container: string;
	replicas: number;
	description?: string;
	tags?: Array<string>;
	meta?: Record<string, unknown>;
};

export type SchemaSpans = {
	/** Per path penuh elemen. */
	elements: Record<string, SchemaSourceSpan>;
	/** Per id relasi, termasuk relasi infra. */
	relations: Record<string, SchemaSourceSpan>;
	flows: Record<string, SchemaSourceSpan>;
	/** Per id environment, dan per `<environment>.<path>` untuk isinya. */
	environments: Record<string, SchemaSourceSpan>;
	/** Per `<jenis>.<id>`, mis. `tech.postgres`; style per `style.<selector>.<nilai>`. */
	config: Record<string, SchemaSourceSpan>;
};

export type SchemaSourceSpan = {
	file: string;
	line: number;
	col: number;
	endLine: number;
	endCol: number;
};

export type SchemaModel = {
	version: "0.6";
	config: SchemaConfig;
	architecture?: SchemaArchitecture;
	elements: Array<SchemaElement>;
	relations: Array<SchemaRelation>;
	flows: Array<SchemaFlow>;
	environments: Array<SchemaEnvironment>;
	/** Lokasi sumber, hanya kalau diminta (`dim parse --spans`). */
	spans?: SchemaSpans;
};
