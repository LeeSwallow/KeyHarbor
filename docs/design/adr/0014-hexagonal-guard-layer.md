# ADR-0014. 헥사고날 구조로 나누고, 평문은 보안 계층(guard) 하나만 다룬다

| 항목 | 값 |
|---|---|
| 상태 | Accepted |
| 날짜 | 2026-10-29 |
| 관련 요구 | R-30, R-31, R-32, R-33, R-34 |

## 맥락

3단계까지의 재구현 워크스페이스는 crate 수는 일곱 개였지만 경계가 흐렸다. `keyharbor-core`가 `SqliteStore`를 직접 썼고, broker의 `ops.rs`(1,000줄 남짓)에 CDP 조작·placeholder 치환·정책 판정 호출·마스킹·사용 기록이 한데 있었으며, `keyharbor run`의 같은 검사는 CLI에 따로 있었다. 평문을 꺼내는 `Vault::resolve`는 누구나 부를 수 있었다. 사용자는 기능별 모듈화와 보안 계층 분리(R-30), 아키텍처 패턴 추천(R-31), ORM이나 계층을 둔 쿼리(R-32), 확장 가능한 스키마(R-33)를 요구했다.

## 결정

1. **헥사고날(Ports & Adapters) + Clean Architecture 의존 규칙.** 포트(trait)는 `keyharbor-domain::ports`에 둔다: `VaultStore`, `RotationLock`, `SessionStore`, `PolicyStore`, `AuditStore`, `SettingsStore`, `KeyStore`, `BrowserPort`, `PageInput`, `FrameInspector`, `SessionRuntime`, `StoreFactory`, `Clock`. 어댑터(sqlite, keystore, broker, supervisor)가 구현하고, core는 포트만 쓰며, 바이너리의 composition root 한 곳(`cli/src/compose.rs`)이 조립한다. 표면(CLI 명령, MCP 도구)은 저장소를 열지도 저장소 포트를 부르지도 않고 core·guard 유스케이스만 부른다. MCP 서버는 의존을 생성자로 받는다.
2. **보안 계층 `keyharbor-guard`.** PDP(`pdp::decide`)와 PEP(`pep::substitute`, `pep::mask`, `pep::origin`), `audit`, `run`을 모은다. (`run`은 `keyharbor run`과 함께 R-52로 없앴다. 검사 사슬은 `BROWSER` 하나다.)
3. **데코레이터 `GuardedBrowser`.** `BrowserPort`를 구현하며 raw 브라우저를 감싼다. 입력의 placeholder는 PEP를 거쳐서만 풀리고, 결과와 오류는 정확히 한 번 마스킹된다. raw CDP 어댑터(`keyharbor-broker::CdpBrowser`)에는 감독자 crate(`keyharbor-supervisor`)만 의존하고, 감독자는 제어 요청을 이것에만 넘기므로 제어 요청이 브라우저에 닿는 길은 이것 하나다(#11, J-74).
4. **Capability `PlaintextAccess`.** `Vault::resolve`·`Vault::mask_values`가 요구한다. core가 guard를 알 수 없으므로 생성자는 숨긴 `pub`이고, 호출 위치(guard, core의 age 내보내기, 테스트)를 `scripts/check-layers.sh`가 제한한다.
5. **영속성은 Diesel 2.3**(동기, `sqlite` + `returning_clauses_for_sqlite_3_35`, `diesel_migrations` 내장 마이그레이션, `libsqlite3-sys` bundled). rusqlite는 워크스페이스에서 없앤다(libsqlite3-sys는 하나만 링크된다). Repository/Data Mapper로 저장 형태(models)와 도메인 타입을 분리한다.
6. **스키마는 바운디드 컨텍스트로 나눈다**(R-33): vault · session · access · audit · config. 컨텍스트마다 schema · models · mappers · repo · 마이그레이션 디렉터리를 갖고, `contexts::CONTEXTS` 레지스트리 순서대로 마이그레이션한다. 컨텍스트끼리 models·mappers·repo를 공유하지 않는다.
7. **항목 종류는 데이터로 정의한다**(R-33): `KINDS: &[KindSpec]`(`FieldSpec { secret, maskable }`). 스키마·도메인·origin 바인딩 기본값·CLI의 비밀 필드 판정·마스킹 대상이 모두 이 표를 읽는다.
8. **SQLite를 유지한다**(R-34). PGlite는 JS/WASM 런타임과 npm이 필요하고, 연결이 하나이며, socket 서버에 SSL이 없다([architecture-proposal](../../history/architecture-proposal.md) DB 선택). 나중에 Postgres 계열 어댑터가 필요하면 `domain::ports`를 구현하는 crate 하나를 더하면 된다.

```mermaid
flowchart TB
  I["interfaces: keyharbor · keyharbor-mcp"] --> S["adapter: supervisor (감독자 프로세스 · 제어 socket)"]
  I --> A["adapters: sqlite · keystore"]
  S --> B["adapter: broker (Chrome · CDP)"]
  S --> G
  I --> G["security: keyharbor-guard (PDP · PEP · GuardedBrowser)"]
  G --> C["application: keyharbor-core (PlaintextAccess)"]
  C -->|"레코드 함수"| V["keyharbor-vault"]
  A -->|"sqlite: id 난수"| X
  V & C --> X["keyharbor-crypto (ADR-0016)"]
  A & B & S & G & C --> D["domain + ports: keyharbor-domain"]
```

| crate | 정상 의존 |
|---|---|
| domain | 없음 |
| crypto | domain ([ADR-0016](0016-crypto-crate.md)) |
| vault | domain, crypto |
| core | domain, vault, crypto |
| guard | domain, core |
| sqlite | domain, crypto (id 난수, J-75) |
| keystore | domain |
| broker | domain |
| supervisor | domain, core, guard, broker |
| mcp | domain, core, guard, supervisor |
| cli | domain, core, guard, sqlite, keystore, supervisor, mcp |

```mermaid
flowchart LR
  subgraph sqlite["keyharbor-sqlite"]
    conn["connection.rs"] --> reg["contexts::CONTEXTS"]
    reg --> v["vault/"] & s["session/"] & a["access/"] & au["audit/"] & c["config/"]
  end
  v -.- mv["migrations/vault/"]
  s -.- ms["migrations/session/"]
  a -.- ma["migrations/access/"]
  au -.- mau["migrations/audit/"]
  c -.- mc["migrations/config/"]
  new["새 컨텍스트 = 모듈 + migrations/&lt;ctx&gt;/ + 레지스트리 한 줄"] -.-> reg
```

## 결과

- 평문 경로가 `PlaintextAccess`를 받는 두 함수로 줄었고, 그 발급 지점이 검사 가능하다. 브라우저 입력의 검사 순서(포커스 frame origin → 정책 → 비우기 → 포커스 재확인 → 입력 → origin 재확인)는 `GuardedBrowser` 한 곳에만 있다.
- 동작·CLI 출력·MCP 도구·DB 스키마·암호문 형식은 바뀌지 않았다. 기존 테스트 125개가 단언 변경 없이 통과한다(테스트 위치와 모듈 경로만 옮겼다).
- 규칙은 `scripts/check-layers.sh`가 CI(repo-checks)에서 강제한다: 의존 표, 암호 원시 crate는 crypto만(ADR-0016), rusqlite 금지, 운영 코드의 원시 SQL 금지(마이그레이션과 테스트만), `PlaintextAccess::issue` 호출 위치, broker의 `cdp`·`browser` 모듈 비공개, 컨텍스트 간 models 공유 금지, 표면은 저장소를 열거나 저장소 포트를 부르지 않음(A), 세션 수준 정책 Action은 guard 표만 고름(J), placeholder 문법은 domain에만(H), 요청자 이름 규칙은 domain `AgentName`에만(I), broker는 domain에만 의존하고 supervisor만 broker에 의존(B), 제어 프로토콜의 `"op"`은 wire 모듈 하나에만(K), 안쪽 crate에 I/O·시계·출력 없음(C)과 드라이버 crate 없음(D), domain의 `serde_json`은 `ports/browser.rs`만(E), 난수와 uuid `v4`는 crypto만(F), security-framework·rmcp·clap은 각자 어댑터에만(G). 규칙마다 위반을 심은 사본으로 실패하는지 `scripts/test-scripts.sh`가 확인한다.
- `PlaintextAccess`는 컴파일러가 아니라 스크립트가 지킨다. 같은 OS 사용자의 악의적 코드를 막는 경계가 아니라 실수를 막는 경계다.
- 도메인 crate는 `thiserror`(저장 port의 `StoreError`, J-260), `anyhow`(브라우저·런타임·설정 port의 오류), `zeroize`(`SecretKey`), `uuid`(id의 파싱·표시, `v4` 기능 없음), `url`(`Origin`), `serde_json`에 의존한다. `serde_json`은 `ports/browser.rs`에만 있다: 페이지를 읽은 결과(snapshot·tabs·navigate)는 페이지의 JSON이고 guard가 통째로 마스킹하므로 값 타입으로 옮기지 않았다. 브라우저 대상은 `Target`, guard가 정하는 결과는 `FillOutcome`·`LoginOutcome` 값이고 제어 프로토콜 모양은 supervisor의 wire가 만든다(규칙 E, J-75). 안쪽 crate(domain·crypto·vault·core·guard)는 I/O·시계·출력이 없고(규칙 C) 드라이버 crate에 의존하지 않는다(규칙 D): 시계는 `Clock`, 키 교체 잠금은 `RotationLock`, 키 저장소는 `keyharbor-keystore`, 파일은 composition root가 읽고 쓴다(#19).
- 데이터 경로·포트 추가만으로 4단계 컨텍스트(`site_states`, `vault_requests`)와 5단계 앱 인터페이스를 붙일 수 있다.
