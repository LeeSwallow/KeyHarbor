# 03. 보안 화이트페이퍼

> 상태: Draft · 2026-10-28 · 양식: [1Password Security Design White Paper](https://1passwordstatic.com/files/security/1password-white-paper.pdf), [Bitwarden Security Whitepaper](https://bitwarden.com/help/bitwarden-security-white-paper/)의 구성(신뢰 모델 → 키 계층 → 암호화 → 데이터 흐름 → 위협 → 한계)을 따른다.
>
> 이 문서는 보안 감사 결과가 아니다. 설계 의도와, 의도적으로 지키지 **않는** 것을 함께 적는다.

## 3.1 보안 목표와 비목표

| 구분 | 내용 |
|---|---|
| **지킨다** | (S1) 에이전트·모델 문맥으로 평문 비밀이 흐르지 않는다. (S2) 디스크의 비밀 필드는 암호문이다. (S3) 금고 파일만 복사해 가서는 복호화할 수 없다. 금고 키는 login keychain에 있고, login keychain 파일은 사용자의 macOS 로그인 암호로 암호화된다. (S4) origin 바인딩이 켜진 항목은 다른 origin의 프레임에 입력되지 않는다. (S5) 기록이 켜져 있으면 값 없는 사용 기록이 남는다. |
| **지키지 않는다** | (N1) 같은 OS 사용자 권한으로 실행되는 악성 프로세스. (N2) 잠금 해제된 Mac에 물리적으로 접근한 사람. (N3) 기기·키 분실 후 복구. (N4) 브라우저 프로필(쿠키 등) 자체의 암호화. (N5) 사용자가 raw CDP를 켠 세션의 마스킹. (N6) 사용자가 "인증 없음"을 고른 관리 앱의 접근 통제. |

N1·N2·N6은 **사용자가 고른 결과**이거나 OS의 몫이다(P2, P6). KeyHarbor는 이를 숨기지 않고 설정 화면과 README에 쓴다.

**셸을 가진 에이전트와 약화 작업 (3단계 강화, R-35).** 에이전트는 사람과 같은 OS 사용자로 `keyharbor` CLI를 실행할 수 있다. 그래서 보호를 약하게 하는 작업(origin 바인딩 끄기, origin 추가, 정책 allow, deny 규칙 삭제, 사용 기록 끄기, 캡처 설정 변경, 만료 연장·제거)은 **stdin과 stderr가 모두 터미널일 때 `/dev/tty`에서 `yes`를 받아야** 한다. 이것은 **약한 경계**다: pty를 흉내 내는 프로그램(`script(1)`, `expect`)은 사람 대신 답할 수 있고, 테스트도 그렇게 확인 경로를 지난다. 명령을 그냥 실행하는 에이전트는 막지만, 터미널을 흉내 내는 에이전트는 막지 못한다(N1과 같은 성격). 5단계 관리 앱은 같은 판정(core `weaken`)을 자체 확인 창으로 묻는다.

## 3.2 신뢰 모델

```mermaid
flowchart LR
  subgraph trusted["신뢰 영역 (KeyHarbor 프로세스)"]
    sup["감독자<br/>평문을 잠시 다룸"]
    vault["kh-vault"]
    app["관리 앱<br/>reveal 경로"]
  end
  subgraph semi["부분 신뢰"]
    mcp["kh-mcp<br/>평문 없음"]
    chrome["Chrome<br/>입력된 평문을 페이지에 보유"]
  end
  subgraph untrusted["비신뢰"]
    agent["에이전트 · 모델"]
    page["웹 페이지 스크립트"]
  end
  os["OS: Keychain · FileVault · 파일 권한"]
  os --> trusted
  agent -->|"placeholder만"| mcp --> sup
  sup -->|"평문 입력"| chrome
  page -.->|"입력된 값 읽기 가능"| chrome
  sup -->|"마스킹된 결과만"| mcp --> agent
```

- **에이전트는 비신뢰**다. 프롬프트 인젝션에 걸릴 수 있다고 가정한다. 그래서 값 조회 도구 자체를 두지 않는다(S1).
- **웹 페이지는 비신뢰**다. 입력된 값은 페이지가 읽을 수 있다. 그래서 *어느 페이지에* 넣는지(origin 바인딩, S4)가 핵심 방어다.
- **Chrome은 부분 신뢰**다. 입력 이후의 값은 Chrome 프로필과 메모리에 남을 수 있다(N4).

## 3.3 키 계층

> **갱신**: 최종 키 계층·레코드 형식·내보내기 형식은 [07 암호화 설계](07-cryptography-design.md)가 정본이다. 이 절은 개요이며, 다른 부분이 있으면 07을 따른다.

```mermaid
flowchart TB
  kc["macOS login keychain<br/>OS 로그인 시 열림"]
  vk["<b>금고 키 VK</b> (KEK)<br/>256-bit · OsRng"]
  subgraph DK["도메인 키 (DB의 DOMAIN_KEY 테이블에 VK로 감싸 저장)"]
    dc["<b>DK_cred</b><br/>자격 증명"]
    dp["<b>DK_pay</b><br/>결제"]
    dr["<b>DK_personal</b><br/>개인정보"]
    dd["<b>DK_dev</b><br/>개발자 (R-40)"]
  end
  fc["login 필드 암호문"]
  fd["secret 필드 암호문"]
  fp["card 필드 암호문"]
  fr["identity · address 필드 암호문"]
  pw["내보내기 비밀번호<br/>(사용자 입력)"]
  ek["<b>내보내기 키 EK</b><br/>Argon2id(pw, salt)"]
  exp["내보내기 파일"]
  kc -->|"generic password 항목"| vk
  vk -->|"wrap: XChaCha20-Poly1305<br/>AD = keyharbor/dk/v1 ‖ domain"| dc & dp & dr & dd
  dc -->|"XChaCha20-Poly1305"| fc
  dp -->|"XChaCha20-Poly1305"| fp
  dr -->|"XChaCha20-Poly1305"| fr
  dd -->|"XChaCha20-Poly1305"| fd
  pw --> ek -->|"XChaCha20-Poly1305"| exp
```

**설계 선택 — 도메인 단위 envelope encryption.** 1Password는 볼트마다, Bitwarden은 조직·항목마다 키를 둔다. 둘 다 공유·동기화가 이유다. KeyHarbor는 공유가 없지만, 관리 대상을 네 도메인(자격 증명·결제·개인정보·개발자, R-40)으로 나눴으므로([02 §2.7.1](02-system-architecture.md#271-도메인-분할-r-24-r-25)) **도메인마다 데이터 키(DK)**를 두고 VK는 DK를 감싸는 키(KEK)로만 쓴다. 항목마다 키를 두지는 않는다. [설계자 판단, [ADR-0011](adr/0011-domain-split.md)]

| 효과 | 설명 |
|---|---|
| VK 교체가 가볍다 | VK를 바꾸면 DK 네 개만 다시 감싼다. 필드 재암호화가 없다 |
| 도메인 단위 교체 | 결제 정보만 의심스러우면 `DK_pay`만 교체하고 card 필드만 재암호화한다 |
| 도메인 단위 선택지 | 이후 "결제 도메인은 인증을 통과해야 복호화" 같은 모드를 도메인 하나에만 붙일 수 있다(P2) |
| 메모리 노출 축소 | 감독자는 그 세션에서 실제로 쓰는 도메인의 DK만 풀 수 있다. 단, 마스킹은 금고 전체 값이 필요하므로(§3.7) 기본 동작에서는 모든 DK를 푼다 |

필드마다 무작위 nonce와 associated data를 쓰므로 필드 간 바꿔치기도 막힌다. 필드 레코드의 `key_id`는 해당 DK의 ID다.

**마스터 비밀번호가 금고 키를 감싸지 않는 이유.** 마스터 비밀번호로 VK를 감싸면, 사용자가 해제하기 전에는 에이전트가 금고를 쓸 수 없다. 이는 P3(막히지 않음)과 충돌한다. 그래서 관리 앱의 인증은 **UI 접근 통제**로 두고, VK는 OS 로그인으로 보호한다. 사용자가 더 강한 보호를 원하면 이후 "에이전트 사용 전 해제 필요" 모드를 선택지로 추가할 수 있다(P2). [설계자 판단]

## 3.4 금고 키 보관 (macOS Keychain)

| 속성 | 값 | 이유 |
|---|---|---|
| 항목 종류 | generic password | 32바이트 키를 그대로 저장 |
| `service` | `io.github.leeswallow.keyharbor` | |
| `account` | 데이터 디렉터리별 vault ID | 데이터 디렉터리마다 다른 키 |
| Keychain 종류 | 파일 기반 **login keychain** | Data Protection Keychain은 entitlement와 유료 Apple Developer 서명이 필요해 "무료·직접 빌드" 원칙과 맞지 않는다. login keychain은 iCloud로 동기화되지 않는다 |
| 접근성 속성 | 지정하지 않음 | `kSecAttrAccessible*`는 Data Protection Keychain에서만 의미가 있다. S3의 근거는 접근성 속성이 아니라 **login keychain 파일 자체의 암호화**다 |
| 생체 인증 조건 | 없음 | P3. 에이전트가 승인 없이 써야 한다 |
| 라이브러리 | `security-framework` crate | Apple Security.framework 바인딩 |

**수명 규칙**
1. 금고 초기화(`vault init`) 때만 키를 만든다. 같은 account의 키가 이미 있으면 **덮어쓰지 않고** 오류를 낸다.
2. 키를 찾을 수 없으면 **새 키를 만들지 않는다**. 기존 암호문을 읽을 수 없는 상태를 조용히 덮어쓰지 않기 위해서다.
3. DB에는 `key_id`만 저장한다. Keychain의 키와 `key_id`가 다르면 오류를 낸다.

**[부분 검증] 실무 위험** — 2026-10-28 실험: 항목을 만든 테스트 바이너리가 같은 항목을 읽고·교체·삭제할 때는 확인 창 없이 0.06초에 끝났다(`keystore` ignored 테스트 2회). **재빌드한 다른 바이너리가 기존 항목을 읽는 경우는 아직 확인하지 않았다.** 2026-10-28 사용자가 실제 login keychain으로 수동 확인을 직접 실행했다: `vault init` → `vault add` → 소스 수정으로 **재빌드한 바이너리**로 `vault list` → `vault rotate-root`가 모두 오류 없이 끝났다(stderr 비어 있음). 확인 창이 떴는지와 몇 번 떴는지는 보고되지 않았다. 코드 서명이 바뀌는 릴리스·업데이트 시점의 동작은 배포 단계(6단계)에서 다시 확인한다. 서명되지 않은 바이너리가 파일 기반 login keychain에 접근하면 macOS가 앱별 ACL 확인 창("keyharbor이(가) 키체인에 접근하려고 합니다")을 띄울 수 있다. 바이너리를 다시 빌드하면 서명이 바뀌어 또 묻는다. 에이전트 사용 중에 이 창이 뜨면 P3에 어긋난다. 1단계에서 (a) 사용자 로컬 빌드의 ad-hoc 서명과 (b) "항상 허용" 1회 설정으로 해결되는지 실제로 확인한다. 둘 다 안 되면 확인 창은 **재빌드·업데이트 직후 한 번** 뜨는 것으로 받아들이고 문서에 적는다. 유료 서명이 필요한 Data Protection Keychain은 쓰지 않는다. [설계자 판단]

이 ACL은 부수 효과로 **다른 바이너리**가 금고 키를 꺼내는 것을 막는다. 예를 들어 에이전트가 `security find-generic-password -w`를 실행하면 확인 창이 뜬다. 하지만 `keyharbor` 바이너리 자체를 실행하는 것은 막지 못한다. 이 점은 §3.12의 열린 질문과 연결된다.

## 3.5 저장 데이터 분류

| 데이터 | 위치 | 보호 | 민감도 |
|---|---|---|---|
| 모든 항목의 모든 필드 — 비밀번호, 카드번호·CVC, 신원·주소, 사람이 붙인 필드 값, 메모 | SQLite `VAULT_FIELD.sealed` | AEAD (도메인 키 DK) | 높음 (결제·개인정보는 최고) |
| 도메인 키 DK × 4 | SQLite `DOMAIN_KEY.wrapped` | AEAD (VK) | 최고 |
| 사람이 붙인 필드의 **이름** | `VAULT_FIELD.field` 평문 | 파일 권한 | 낮음–중간 (무엇을 저장했는지 드러남) |
| 항목 이름, 종류, origin 목록 | SQLite 평문 | 파일 권한 0600 · FileVault | 중간 (어떤 서비스를 쓰는지 드러남) |
| 세션 이름, 상태, 인계 origin | SQLite 평문 | 동일 | 중간 |
| 사이트 로그인 상태 | SQLite 평문 | 동일 | 중간 |
| 사용 기록 | SQLite 평문, **값 컬럼 없음** | 동일 | 중간 |
| 쿠키·localStorage 등 | 브라우저 프로필 | Chrome·OS 기본 보호 (N4) | 높음 |
| VK | Keychain | OS | 최고 |
| 내보내기 파일 | 사용자 지정 경로 | AEAD (EK) | 높음 — 보관은 사용자 책임 |

## 3.6 암호 프리미티브와 포맷

### 3.6.1 프리미티브

| 용도 | 알고리즘 | 라이브러리 | 선택 이유 |
|---|---|---|---|
| 필드 암호화 | **XChaCha20-Poly1305** (AEAD) | `chacha20poly1305` (RustCrypto) | 192-bit nonce → 무작위 nonce 충돌 걱정이 없음. AES-NI 의존 없이 일정한 성능. OpenKeylet 선례 |
| 난수 | OS CSPRNG | `rand_core::OsRng` / `getrandom` | |
| 내보내기 키 유도 | **Argon2id** | `argon2` (RustCrypto) | 메모리 하드. RFC 9106 권고 |
| 비밀 메모리 정리 | — | `zeroize`, `secrecy` | 평문·키의 drop 시 덮어쓰기. age 가져오기는 필드 값을 역직렬화하자마자 `Zeroizing`에 담고, 내보내기 JSON은 지우는 버퍼에 쓴다. serde_json이 이스케이프된 문자열을 풀 때 쓰는 내부 작업 버퍼는 지우지 못한다(J-190) |
| 비밀번호 생성 (관리 앱) | 균등 무작위 선택 | `rand` + `OsRng` | |

알고리즘은 **직접 구현하지 않는다**(P7).

### 3.6.2 필드 암호문 레코드 v1

```text
 0        1                 17                        41                 41+n+16
 +--------+-----------------+-------------------------+--------------------+
 | ver=1  | key_id (16 B)   | nonce (24 B)            | ciphertext ‖ tag   |
 +--------+-----------------+-------------------------+--------------------+
 AD = "keyharbor/field/v1" ‖ 0x00 ‖ item_id(16 B) ‖ field_name(UTF-8)
```

```mermaid
flowchart LR
  pt["평문 필드"] --> seal
  vk["VK"] --> seal
  n["nonce ← OsRng 24B"] --> seal
  ad["AD = 도메인 태그 ‖ item_id ‖ field"] --> seal
  seal["XChaCha20-Poly1305.seal"] --> rec["ver ‖ key_id ‖ nonce ‖ ct ‖ tag"]
```

- **AD에 item_id·field를 넣는 이유**: 공격자가 DB에서 `github.password`의 암호문을 `bank.password` 자리로 옮기면 복호화가 실패한다(바꿔치기 방지).
- **ver·key_id를 앞에 두는 이유**: 키 교체와 포맷 변경 중에 레코드마다 어떤 키·포맷인지 알 수 있다.
- 복호화 실패는 하나의 오류 종류로만 보고한다(어느 단계에서 실패했는지 드러내지 않는다).

### 3.6.3 내보내기 파일

> **대체됨**: 내보내기는 [age 형식](07-cryptography-design.md#77-내보내기가져오기-age-형식)을 쓴다. 아래 자체 형식은 검토 기록으로 남긴다.

```text
magic "KHEXPORT" ‖ ver=1 ‖ argon2id params (m, t, p) ‖ salt (16 B) ‖ nonce (24 B) ‖ ciphertext ‖ tag
plaintext = JSON { items: [...], policies: [...] }   (세션·프로필·기록은 제외)
AD = 헤더 전체
```

- Argon2id 기본 파라미터: **m = 64 MiB, t = 3, p = 4** (RFC 9106 §4의 두 번째 권고 설정). 헤더에 기록하므로 나중에 바꿔도 이전 파일을 읽을 수 있다.
- 브라우저 프로필은 내보내지 않는다(N4). 로그인은 다시 해야 한다.

## 3.7 마스킹 알고리즘

**입력**: 에이전트로 보낼 문자열(snapshot·텍스트·오류) `T`, 감독자 메모리의 비밀 집합 `{(placeholder_i, value_i)}`

```mermaid
flowchart TD
  start["세션 시작 또는 금고 변경"] --> build["패턴 집합 구성<br/>각 value_i에 대해<br/>원문 · percent-encoding · HTML 엔티티"]
  build --> ac["Aho-Corasick 오토마톤 빌드<br/>(겹치는 일치까지 모두)"]
  T["응답 문자열 T"] --> scan["T를 한 번 스캔 O(|T| + 일치 수)"]
  ac --> scan
  scan --> rep["값이 덮는 구간을 placeholder로 치환<br/>겹치면 함께 가림"]
  rep --> out["마스킹된 T'"]
```

| 결정 | 내용 | 이유 |
|---|---|---|
| 알고리즘 | Aho-Corasick 다중 패턴 (`aho-corasick` crate) | 비밀이 많아도 응답 길이에 선형. 정규식 OR보다 예측 가능 |
| 매칭 | 모든 일치의 합집합 (J-308) | 겹치는 값이 서로의 일부를 드러내지 못한다. 다른 값 안에 든 값은 바깥 값의 자리표시자 하나로 가린다 |
| 변형 | 원문, percent-encoding, HTML 엔티티 | 페이지 텍스트·URL에서 흔한 형태. [설계자 판단] |
| 카드번호 변형 | 숫자만, 4자리마다 공백, 4자리마다 `-`, 앞 6·뒤 4만 남긴 형태는 **가리지 않음**(사이트가 보여 주는 마스킹 표기라서) | 결제 페이지는 번호를 다양하게 끊어 보여 준다 |
| 대상 범위 | **금고 전체**의 모든 필드 값 (정책상 그 에이전트가 쓸 수 없는 항목 포함) | 다른 항목의 값이 페이지에 우연히 나타나도 가려야 한다 |
| 최소 길이 | 4자 미만 값(예: 카드 유효기간 `12`, 국가 코드)은 **가리지 않는다** | 짧은 값은 거의 모든 텍스트에서 일치해 응답을 망가뜨린다. CVC(3–4자리)는 4자리만 가린다. [설계자 판단] |
| 갱신 | DB의 `vault_version` 카운터를 응답마다 확인하고, 바뀌었으면 오토마톤을 다시 만든다 | CLI·관리 앱은 다른 프로세스라서 감독자가 변경을 알 방법이 필요하다. 카운터 조회는 가볍다 |
| 적재 시점 | 감독자가 **첫 브라우저 도구 응답** 직전에 한 번 복호화 | 세션 시작만으로 Keychain에 접근하지 않게 한다 |
| 짧은 비밀 | 4자 이상이면 흔한 말이어도 가린다. 4자 미만은 위 "최소 길이"대로 가리지 않는다(`MIN_MASKED_CHARS = 4`) | 4자 이상에서는 오탐(일반 단어가 가려짐)이 누출보다 낫다 |
| JSON 이스케이프 변형 (3단계 강화 I2) | `"`·`\`·제어 문자를 JSON 문자열 안의 형태(`\"`, `\\`, `\u001f`)로도 찾는다 | snapshot 줄은 이름·값을 JSON 문자열로 쓴다. 브로커에는 마스커가 없어(ADR-0014) JSON으로 만들기 전에 가릴 수 없으므로 변형으로 막는다 (J-62) |
| form-urlencoded 변형 (I5) | 영숫자와 `*-._`만 그대로, 공백은 `+`, 나머지는 `%XX` | 브라우저가 폼 필드를 보내는 형식이라 GET 폼 뒤의 URL에 이 모양으로 나타난다 |
| 치환받은 요소 (C1) | 세션 동안 치환 텍스트를 받은 요소(backendNodeId)는 snapshot에서 값을 `[redacted]`로, 그 안의 텍스트도 `[redacted]`로 보인다 | Backspace·Delete로 값을 조금 바꾸거나 password 칸을 text로 바꾸면 마스커가 놓친다. 값이 아니라 요소를 기억해 막는다 |
| 요청 속 값 (I1) | 에이전트가 보낸 URL·입력 텍스트·selector·키·탭 id에 금고 값(어떤 변형이든)이 있으면 요청을 거부하고 `mask_probe`를 기록한다(항목 이름 없이). 세션에서 세 번이면 치환을 잠그고 텍스트가 든 요청을 모두 거부한다 | 그렇지 않으면 후보 목록을 URL에 넣고 응답의 placeholder 위치로 값을 맞힐 수 있다(마스커가 추측 확인 도구가 된다) |
| 구조적 제거 | snapshot 생성 시 `input[type=password]`의 value는 항상 제외 | 금고 밖 비밀(사용자가 직접 친 값)도 막음 |
| 메모리 | 패턴 집합은 감독자 메모리에만, `Zeroizing`으로 보관 | |

**한계 (명시)**
- 스크린샷에서는 KeyHarbor가 값을 넣은 요소만 가린다. 찍는 동안 그 요소의 글자를 원(●)으로 그리게 하고(`-webkit-text-security`, `<select>`는 글자를 투명하게), 찍은 뒤 되돌린다. 스타일은 페이지 스크립트가 아니라 CDP DOM 명령으로 바꾸므로 페이지가 그 호출을 가로채지 못한다. 가리지 못하면 찍지 않는다(J-121). 사람이 직접 친 값, 페이지가 그 값을 다른 곳에 다시 그린 것, 찍는 순간 페이지 스크립트가 스타일을 되돌리는 것은 그대로 찍힌다.
- base64 등 다른 인코딩, 여러 노드에 쪼개진 비밀은 놓칠 수 있다.
- 금고에 **없는** 새 비밀(사이트가 발급한 API 토큰 등)은 알 수 없다. 이후 패턴 기반 탐지(gitleaks 규칙 등)를 선택 기능으로 둘 수 있다.
- raw CDP를 켠 세션은 모두 우회된다(N5).
- **엔트로피가 낮은 값(4–6자리 PIN, 짧은 코드)은 S1 보장이 약하다.** I1 차단은 세션마다 세 번의 예/아니오 답을 남긴다(세 번째에 잠긴다). 새 세션마다 몇 비트씩 새어 나갈 수 있으므로 4자리 PIN은 수 개 세션이면 맞힐 수 있다. 짧은 값은 금고에 두되 에이전트 정책으로 막는 편이 안전하다.
- **흔한 말을 비밀 필드에 두면 오탐이 난다.** "해당없음"·"none" 같은 값은 페이지의 같은 글자까지 가리고, 에이전트가 그 말을 치면 I1 차단으로 거부되며 세 번이면 잠긴다. 그래서 비밀 필드(plain이 아닌 것)에 흔한 말, 너무 단순한 값(한 글자 반복, 4자리 이하 숫자), 4자 미만 값을 저장하면 CLI(`vault add`·`edit`·`fulfill`)와 관리 앱(편집기, 보안 입력 창)이 **항목·필드·이유만** 담은 경고를 낸다. 값은 경고에 넣지 않고 저장은 막지 않는다. 비밀이 아닌 값은 `--plain`으로 두면 가리지 않는다. 판정은 `CommonValueReason::of` 한 곳이다(J-230).
- **일회용 코드(#206)는 입력한 뒤 잠깐만 가린다.** 금고 마스커는 금고 버전마다 한 번 만들어 30초마다 바뀌는 코드를 담지 못한다. 그래서 guard가 `{{otp:<항목>}}`으로 코드를 넣을 때 그 주기와 직전·다음 주기의 코드 세 개를 세션의 작은 마스커(`guard::codes`)에 더하고, 입력한 때부터 두 주기 동안 응답에서 `{{otp:<항목>}}`으로 바꾼다. 금고 값을 먼저 가리고 코드를 다음에 가린다(코드가 긴 값 안에 있어도 그 값의 일치를 깨지 않게). 6자리 숫자라 그 1분 동안 페이지의 같은 숫자(가격·주문 번호의 일부)도 가려질 수 있다: 오탐이 누출보다 낫다(J-292). 두 주기가 지난 뒤 페이지가 코드를 다시 보이면 가리지 않는다. 그 코드는 이미 쓸 수 없다.
- 치환받은 요소를 가리는 것은 그 요소의 snapshot뿐이다. 페이지 스크립트가 편집된 값을 다른 요소·URL로 옮기면 변형이 맞지 않는 한 보인다. 스크린샷에서는 옮겨 그린 값을 가리지 못한다.
- 3단계 구현: Aho-Corasick 오토마톤은 패턴 사본을 자기 메모리에 두며 해제할 때 지우지 않는다(`Zeroizing`은 패턴을 만드는 동안만). 값을 읽지 못하거나 오토마톤을 만들지 못하면 응답을 보내지 않는다(J-36, J-150).
- **I1 차단은 요청 하나 안의 글자만 본다.** 값을 여러 `browser_type` 요청에 조각으로 나눠 치고 snapshot으로 placeholder가 생기는지 보면 `mask_probe`가 세어지지 않는다. 엔트로피가 낮은 값(PIN, CVC)은 이 길로 맞힐 수 있다. 고치지 않았다(§3.11 16).
- **겹치는 값은 함께 가린다(J-308, #251).** draft 값도 마스커에 들어간다. 전에는 leftmost-longest 한 번 일치라, 에이전트가 `vault_put`으로 진짜 값 앞의 글과 그 값의 알려진 앞부분(`key: sk-`)을 값으로 넣으면 그 일치가 이기고 진짜 값의 나머지가 남았다. 지금은 모든 일치(겹치는 것 포함)를 찾아 어느 값이든 덮는 바이트를 모두 가린다.

## 3.8 치환 입력의 origin 확인

```mermaid
flowchart TD
  a["fill(target, template)"] --> b["target → backendNodeId<br/>DOM.describeNode → frameId"]
  b --> c["Page.getFrameTree → frame.url"]
  c --> d["Origin = scheme://host:port<br/>(기본 포트 정규화, IDN → punycode)"]
  d --> e{"item.origin_binding?"}
  e -- 꺼짐 --> g
  e -- 켜짐 --> f{"Origin ∈ item.origins<br/>(정확 일치)"}
  f -- 아니오 --> x["거부 · audit"]
  f -- 예 --> g["DOM.focus(target) → Input.insertText"]
  g --> h["입력 후 frame.url 재확인"]
  h --> i{"origin 동일?"}
  i -- 예 --> ok["ok · audit"]
  i -- 아니오 --> w["경고 audit<br/>(이미 입력된 값은 되돌릴 수 없음)"]
```

- **정확 일치**: `https://github.com`은 `https://gist.github.com`과 다르다. 서브도메인 와일드카드는 1차 범위에 넣지 않는다. [설계자 판단]
- **최상위 문서가 아니라 대상 요소의 프레임**을 본다. 교차 출처 iframe에 넣는 것을 막기 위해서다.
- **TOCTOU**: 확인과 입력 사이에 프레임이 이동할 수 있다. 입력 후 재확인은 *탐지*이지 *예방*이 아니다. 이 한계를 문서에 남긴다.
- **3단계 구현 (J-35)**: 텍스트가 실제로 들어가는 곳은 포커스가 있는 요소이므로, 각 frame의 격리 world에서 `document.activeElement`를 따라 내려가 그 요소의 frame을 찾고, 브라우저가 보고하는 그 frame의 `securityOrigin`을 쓴다. `fill`은 포커스가 대상 요소에 있는지, 값을 비운 뒤에도 그대로인지 확인한다. 다른 사이트의 iframe(OOPIF)은 별도 CDP target이라 아직 입력 대상이 되지 못한다.
- **3단계 강화 (C1–C3, I3, I4)** — 입력 검사는 아래 순서로 한다. 각 항목 검사는 guard `pdp/checks/`의 검사 객체 체인이다(J-55).

```mermaid
flowchart TD
  r["fill / type / browser_login"] --> l["요청 속 금고 값? (I1) → 거부·mask_probe"]
  l --> sel["selector 문법 (I3): 태그 · #id · .class · [name|type|id|aria-label|data-testid=…] · 공백/> · :nth-of-type"]
  sel --> st["탐색 정착 대기 (I4): 메인 frame 탐색 중이면 최대 3초, 클릭·키 뒤 250ms"]
  st --> f["포커스 찾기 (C2): activeElement → 열린 shadowRoot.activeElement →<br/>frameId가 있는 요소(iframe·frame·object·embed·fencedframe)면 그 문서로<br/>닫힌 shadow root·들어갈 수 없는 frame은 거부"]
  f --> e["요소 정보 (DOM.describeNode): 태그·type·autocomplete·contenteditable"]
  e --> ch["항목별 검사 체인: 폐기 → 만료 → 정책 → 일회용 코드(otp) → origin/no-origin → 필드 존재 → 필드 종류(password는 password 칸에만) → 텍스트를 받는 요소"]
  ch --> nav["탐색 횟수가 그대로인가 (I4) → 아니면 거부"]
  nav --> ins["요소 표시(taint, C1) → Input.insertText"]
  ins --> re["포커스 재확인 (C2): 다르면 세션 치환 잠금 + substitution_locked"]
  re --> o["origin 재확인: 다르면 경고 audit"]
```

- **잠금은 사람만 푼다 (#190, J-220).** 포커스 이동(C2)이나 요청 속 금고 값 세 번(I1)으로 잠긴 세션은 판정 그대로 잠긴다. 정상 페이지(자동 완성 위젯, 흔한 말이 secret 값인 경우)에서도 걸릴 수 있어서, 사람은 세션을 새로 열지 않고 잠금을 풀 수 있다: CLI `keyharbor unlock <id>`(약화 작업 `WeakeningOp::SessionUnlock`, 터미널 확인)와 관리 앱 세션 카드의 [다시 허용](`Authenticator` challenge `PolicyChange`). 감독자의 제어 요청 `unlock` 하나가 guard의 잠금과 probe 수를 되돌리고, 푼 것을 `substitution_locked`/`unlocked`(누가 풀었는지, 값 없음)로 기록한다. MCP에는 이 도구가 없고, 감독자는 `agent`를 단 `unlock` 요청을 거부한다(MCP 서버의 요청은 언제나 `agent`를 단다).

```mermaid
sequenceDiagram
  participant 사람 as 사람 (터미널 · 관리 앱)
  participant 핵심 as core session::unlock
  participant 감독 as 감독자 (제어 socket)
  participant 가드 as guard
  participant 에이전트 as 에이전트 (MCP)
  사람->>핵심: unlock(id)
  핵심->>감독: status → locked?
  핵심->>사람: Confirm (TtyConfirm · [다시 허용] 누름)
  핵심->>감독: {"op":"unlock"} (agent 없음)
  감독->>가드: unlock → 잠금·probe 수 되돌림
  가드-->>감독: substitution_locked/unlocked 기록
  에이전트-x감독: {"op":"unlock","agent":…}
  Note over 에이전트,감독: 도구 없음 · agent를 단 요청은 거부
```

- **개발자 도메인 항목(`secret`)과 `credential`은 브라우저에서 언제나 origin에 묶인다(R-36, J-58).** origin 목록이 비면 `no-origin`으로 거부하고, 목록에 없는 frame이면 `origin`으로 거부한다. 프롬프트 인젝션으로 공격자 페이지 입력란에 API 키를 넣게 하는 유출을 막는다. origin 추가는 사람 확인이 필요한 약화 작업이다.
- **개인정보 항목(`identity`·`address`)은 어디든 입력되지만**, 처음 쓰이는 origin이면 `first_use_origin`을 기록한다.
- **남는 TOCTOU**: 탐색 이벤트는 CDP에서 비동기로 온다. 확인과 `Input.insertText` 사이에 시작된 탐색은 거의 다 잡지만, 이벤트가 입력 뒤에 도착하는 경우까지 없애지는 못한다. 다른 frame의 탐색도 페이지 전체 탐색 횟수를 올리므로 드물게 정상 입력이 거부될 수 있다(재시도하면 된다).
- **보내지 않을 페이지에 값을 남기지 않는다(#220, J-304).** `browser_fill`(`fill_checked`)은 값이 들어갔을 수 있는 뒤에 입력이 실패하거나(포커스 이동, 페이지 사라짐) 입력 뒤 frame이 다른 origin이면(`origin_changed`) 그 요소를 다시 비운다. 비우기는 최선 노력이다: 요소가 문서와 함께 사라졌으면 비울 것이 없다. 실패나 `origin_changed` 경고는 그대로 돌려주고 `origin_changed_after_fill`을 기록한다. `browser_login`은 뒤 칸이 거부되거나 Enter가 실패하면 그때까지 채운 입력칸을 모두 비운 뒤 오류를 돌려준다. 다루지 않는 것: `browser_type`(대상 요소를 모른다), 사이트가 스스로 거절한 제출(비밀번호가 틀렸다는 페이지)은 guard가 알 수 없다.
- **카드와 결제사 iframe**: 결제 폼은 대개 결제사 도메인의 iframe 안에 있다(예: Stripe Elements는 `https://js.stripe.com`). 그래서 `card` 항목의 origin 목록에는 상점 origin과 결제사 origin을 **함께** 등록한다. 관리 앱은 카드를 처음 쓸 때 거부된 origin을 사용 기록에 보여 주고, 사용자가 한 번에 추가할 수 있게 한다.


### 3.8.1 일회용 코드 `{{otp:<항목>}}` (#206, R-48(3))

로그인 항목의 `totp_seed`(base32 또는 `otpauth://totp/` URI)로 그 순간의 RFC 6238 코드를 만들어 입력한다. 코드 계산은 `keyharbor-crypto::otp`(totp-rs)만 한다(07 §7.4.4). placeholder는 `{{secret:…}}`과 같은 치환 경로를 지나고, 검사 체인에 `pdp/checks/otp.rs` 한 칸이 더해진다.

```mermaid
flowchart TD
  t["fill / type: {{otp:bank}}"] --> c1{"설정 agent_otp<br/>(기본 꺼짐)"}
  c1 -- 꺼짐 --> d1["거부 otp-off · audit<br/>에이전트는 사람에게 넘긴다"]
  c1 -- 켜짐 --> c2{"항목 otp_allowed<br/>(기본 켜짐)"}
  c2 -- 꺼짐 --> d2["거부 otp-not-allowed"]
  c2 -- 켜짐 --> c3{"origin 바인딩 켜짐<br/>그리고 origin 있음"}
  c3 -- 아니오 --> d3["거부 no-origin"]
  c3 -- 예 --> c4{"시드 있음"}
  c4 -- 아니오 --> d4["거부 not_found"]
  c4 -- 예 --> c5{"포커스 frame origin ∈ 항목 origins<br/>(정확 일치)"}
  c5 -- 아니오 --> d5["거부 origin"]
  c5 -- 예 --> ok["guard가 PlaintextAccess로 시드를 열어<br/>지금 코드 계산 → 입력<br/>코드 3개를 두 주기 동안 마스킹 · otp_used(값 없음)"]
  style d1 fill:#fde
  style ok fill:#dfd
```

- **한계: 같은 금고의 비밀번호와 시드는 2단계 인증을 사실상 1단계로 만든다.** 금고와 그 키를 가진 사람(또는 에이전트를 조종하는 프롬프트 주입)은 두 요소를 모두 쓸 수 있다. 그래서 설정 `agent_otp`는 **기본 꺼짐**이고 켜는 것은 약화 작업(사람 확인, §3.12.1), 끄는 것은 확인 없이 된다. 켠 뒤에도 항목마다 `vault edit <항목> --otp-allowed off`로 끌 수 있고, 다시 켜는 것은 약화 작업이다.
- 코드는 **origin에 묶인 항목**에서만, 포커스된 frame의 origin이 항목 origin과 정확히 같을 때만 나간다. 묶이지 않은 로그인은 코드를 주지 않는다(`no-origin`). 피싱 페이지로 코드를 넘기는 길은 비밀번호와 같은 방식으로 막힌다.
- 응답 마스킹은 §3.7, 사용 기록은 `otp_used`(항목·origin·결과만), 거부는 `secret_denied`에 `otp-off`·`otp-not-allowed`. 코드와 시드는 응답·기록·오류 어디에도 쓰지 않는다.
- 일회용 코드는 페이지로만 간다.
- 시드는 저장할 때 검사한다: base32(공백·`-`·`=`·대소문자 무시, 10바이트 이상)나 `otpauth://totp/` URI(`algorithm` SHA1·SHA256·SHA512, `digits` 6–8, `period`)가 아니면 값 없이 거부한다. 가져오기는 검사하지 않는다(#206 이전 백업에 아무 글자나 든 시드가 있을 수 있다, J-291).
- `{{secret:<항목>.totp_seed}}`로 시드 자체를 입력하는 길은 막지 않았다. 묶인 사이트에만 들어가고 에이전트는 그 값을 볼 수 없어 코드를 만들 수 없다(J-293).

## 3.9 위협 모델 (STRIDE)

| # | 범주 | 위협 | 완화 | 남는 위험 |
|---|---|---|---|---|
| T1 | Information disclosure | 인젝션된 에이전트가 비밀 값을 출력하게 유도 | 값 조회 도구 없음, 응답 마스킹, 스크린샷에서 채운 요소 가림 | 스크린샷 속 페이지가 옮겨 그린 값·인코딩 변형 |
| T2 | Information disclosure | 에이전트가 피싱 페이지에 `{{secret:bank.password}}` 입력 | origin 바인딩(기본 켜짐), 프레임 단위 확인 | 바인딩을 끈 항목, TOCTOU |
| T3 | Information disclosure | 에이전트가 placeholder를 검색창 등에 입력한 뒤 snapshot으로 읽기 | 마스킹이 응답에서 값을 다시 가림 | 페이지가 값을 외부로 전송하는 것은 막지 못함 (T2 완화에 의존) |
| T4 | Information disclosure | DB 파일 탈취 | 비밀 필드 AEAD, VK는 Keychain(`ThisDeviceOnly`) | 평문 메타데이터 노출 |
| T5 | Tampering | DB에서 암호문을 다른 항목으로 바꿔치기 | AD에 item_id·field | — |
| T6 | Tampering | DB에서 origin 목록을 조작 | 같은 OS 사용자만 가능 (N1) | 보호하지 않음 |
| T7 | Spoofing | 다른 프로그램이 `--agent` 이름을 사칭 | 기록용 식별자임을 명시 | 보호하지 않음 (N1) |
| T8 | Spoofing | 로컬 프로세스가 감독자 socket에 명령 | 0600 권한, 데이터 디렉터리 0700. `run/`·`profiles/`·`shots/`는 이미 있는 폴더여도 0700으로 닫는다(J-305) | 같은 OS 사용자 (N1) |
| T9 | Elevation | raw CDP로 정책·마스킹 우회 | 기본 꺼짐, 세션별 선택, 경고 표시 | 켠 세션은 보호하지 않음 (N5) |
| T10 | Repudiation | 누가 비밀을 썼는지 모름 | 사용 기록 | 사용자가 기록을 끌 수 있음 (P2) |
| T11 | DoS | Keychain 확인 창으로 에이전트 정지 | 단일 바이너리, 서명 고정 검토 (§3.4) | [미검증] |
| T12 | Information disclosure | 로그·패닉 메시지에 평문 | 비밀 타입의 `Debug` 비구현, 합성 비밀 누출 검사 | 의존성 내부 로그 |
| T13 | — | (해당 없음, R-52로 제거) `keyharbor run`의 자식 프로세스가 값을 내보냄, 인자 치환 값이 `ps`에 보임(T13a), 로컬 조회 socket(T13b) | `run`·`env` 종류·조회 socket이 없다. 값은 브라우저 페이지로만 간다 | 셸 명령에 값을 주는 길이 없다(J-297) |
| T14 | Information disclosure | 셸을 가진 에이전트가 `keyharbor` CLI의 평문 출력 경로를 직접 실행하거나 보호를 약하게 함 | CLI에 평문 출력 경로 없음 (§3.12 A), 약화 작업은 터미널 확인 (§3.12) | 관리 앱 GUI 자동화·프로세스 메모리 (N1), 터미널 확인은 pty 흉내로 우회 가능한 약한 경계 |
| T15 | Information disclosure | 카드번호가 상점 페이지 텍스트로 다시 표시됨 | 카드번호 변형 마스킹 | 사이트 고유 표기 |
| T16 | Information disclosure | 치환 뒤 Backspace·Delete·type 전환으로 값을 조금 바꿔 snapshot으로 읽기 (C1) | 치환받은 요소는 세션 동안 `[redacted]`, password 필드는 password 칸에만 | 페이지 스크립트가 값을 다른 곳으로 옮기는 경우 |
| T17 | Spoofing | 열린 shadow root 안 iframe, `<object>`·`<embed>`로 다른 origin에 입력 (C2) | 포커스를 shadow root와 frame host 끝까지 따라감, 입력 뒤 포커스가 바뀌면 세션 잠금 | 닫힌 shadow root는 거부로만 처리 |
| T18 | Information disclosure | 마스커를 추측 확인 도구로 쓰기 (I1) | 값이 든 요청 거부, 세 번이면 잠금 | 저엔트로피 값 (§3.7) |
| T19 | Information disclosure | `[value^=…]`·`:has`·`:placeholder-shown` 같은 selector로 값 추측 (I3) | 구조적 selector만 허용. CSS 이스케이프는 식별자 글자만 나타낼 수 있다: 이스케이프한 따옴표·괄호·쉼표·콜론·공백은 거부한다(J-298). 검사기와 브라우저가 서로 다른 selector로 읽는 것(`[type=\"x], input[value^=a], [type=y\"]`)을 막는다 | — |
| T20 | Tampering | 클릭으로 탐색을 시작해 확인과 입력 사이에 문서를 바꿔치기 (I4) | 탐색 정착 대기, 탐색 횟수 비교 | 이벤트 지연 (§3.8) |

## 3.10 관리 앱 인증

```mermaid
classDiagram
  class Authenticator {
    <<trait>>
    +id() str
    +challenge(scope) Result
  }
  class NoneAuth {
    +challenge() 항상 Grant
  }
  class OsAuth {
    LocalAuthentication
    향후
  }
  class MasterPassword {
    Argon2id 검증값
    향후
  }
  class Totp {
    향후
  }
  class SecurityKey {
    WebAuthn / CTAP
    향후
  }
  class Combined {
    여러 Authenticator 모두 통과
    향후
  }
  Authenticator <|.. NoneAuth
  Authenticator <|.. OsAuth
  Authenticator <|.. MasterPassword
  Authenticator <|.. Totp
  Authenticator <|.. SecurityKey
  Authenticator <|.. Combined
```

- **이번 구현은 `NoneAuth`만** 만들고 기본값으로 쓴다. [사용자 결정 R-21]
- `scope`는 `OpenApp`, `Reveal`, `Edit`, `Export`, `PolicyChange`로 나눈다. 사용자가 어떤 scope에 인증을 걸지 고르는 설정은 자리만 둔다.
- 설정 화면은 "현재: 인증 없음 — 이 Mac 사용자 계정으로 접근할 수 있는 누구나 금고를 볼 수 있습니다"를 보여 준다. 막지 않는다(P2).
- 관리 앱 인증은 **UI 통제**이며 VK를 보호하지 않는다(§3.3). CLI에는 평문 보기가 없으므로(§3.12 (A)) 이 trait을 부르는 쪽은 관리 앱뿐이다.

**구현 위치** [설계자 판단 J-126]: port `Authenticator`·`AuthScope`와 어댑터 `NoneAuth`는 `app/src/auth.rs`에 있다(부르는 쪽이 앱 하나라 domain에 두지 않았다). `app/src/main.rs`가 `NoneAuth`를 `Ctx`에 한 번 넣고, 명령은 다른 일을 하기 전에 `ctx.challenge(scope)`를 부른다. 거절(`Refused`)이면 오류로 끝나고 아무것도 바뀌지 않는다. 시험은 `app/tests/auth.rs`.

| scope | 앱의 호출 지점 (`app/src/commands/`) |
|---|---|
| `OpenApp` | `open_app`: 시작할 때(창은 숨긴 채로 뜬다)와 메뉴 막대 "열기". 시작할 때 거절되면 창은 숨긴 채 메뉴 막대에만 남고 "열기"가 다시 묻는다(J-177) |
| `Reveal` | `reveal`, 이것을 거치는 `copy_value` |
| `Edit` | 항목 추가·편집·이름 바꾸기·삭제, draft 확정·폐기, 정보 요청 응답·거절 |
| `Export` | 앱에 내보내기 명령이 아직 없다. 생기면 같은 자리에서 부른다 |
| `PolicyChange` | 설정 바꾸기, 규칙 추가·삭제, 세션 잠금 풀기(`unlock_session`, J-220) |

```mermaid
sequenceDiagram
  participant 창 as 창 (ui)
  participant 명령 as 앱 명령
  participant 인증 as Authenticator
  participant 처리 as core · guard
  창->>명령: reveal(item, field)
  명령->>인증: challenge(Reveal)
  alt 통과 (NoneAuth는 언제나)
    명령->>처리: guard reveal
    처리-->>창: 값 (기록됨)
  else Refused
    명령-->>창: 오류, 아무것도 하지 않음
  end
```

사이드바와 설정 화면의 "인증 없음"은 overview가 싣는 포트의 `id()`(`none`)에서 그린다.

## 3.11 알려진 한계 요약

1. 같은 OS 사용자의 악성 프로세스로부터는 보호하지 않는다.
2. 인코딩 변형·금고 밖 비밀, 스크린샷 속 KeyHarbor가 채운 요소 밖의 값은 마스킹하지 못한다.
3. 입력된 비밀은 페이지와 Chrome 프로필에 남는다.
4. origin 확인에는 TOCTOU 구간이 있다.
5. 키·기기를 잃으면 복구할 수 없다. 내보내기 파일 보관은 사용자 책임이다.
6. 이 설계는 감사받지 않았다.
7. (해당 없음. `keyharbor run`을 R-52로 없앴다. 값은 브라우저 페이지로만 간다.)
8. 약화 작업의 터미널 확인은 pty를 흉내 내는 프로그램이 대신 답할 수 있다.
9. 엔트로피가 낮은 값(짧은 PIN)은 세션을 여러 번 열면 마스커 거부로 조금씩 추측할 수 있다.
10. 확인과 입력 사이의 탐색은 이벤트가 늦게 오면 놓칠 수 있다.
11. 4자보다 짧은 값(세 글자 이름 등)은 가리지 않는다. KeyHarbor가 채운 입력칸은 snapshot에서 가려지지만, 페이지가 그 값을 다른 곳에 다시 쓰면 결과에 보인다. 그런 값이나 흔한 말을 비밀 필드에 저장하면 값 없이 경고한다(3.7, J-230).
12. ego lite 세션은 셸을 가진 에이전트가 채운 값을 읽을 수 있다(§3.13).
13. (해당 없음. 로컬 조회 socket을 R-52로 없앴다.)
14. 세션의 치환 잠금(§3.8)은 사람이 풀 수 있고, 푼 것은 사용 기록에 남는다. 감독자의 제어 socket은 같은 OS 사용자의 요청을 구분하지 못하므로, MCP 서버를 거치지 않고 socket에 `agent` 없는 `unlock`을 직접 쓰는 프로세스는 막지 못한다(1번과 같은 경계, J-220). 풀면 그 세션의 probe 수도 처음부터 다시 세므로 9번의 추측 기회가 늘어난다. 그래서 사람만 푼다.
15. `agent_otp`를 켜면 같은 금고의 비밀번호와 OTP 시드로 2단계 인증이 사실상 1단계가 된다. 그래서 기본은 꺼짐이고 켤 때 사람이 확인한다(§3.8.1). 입력한 일회용 코드는 두 주기 동안만 가리고, 그동안 같은 6자리 숫자도 가려질 수 있다.
16. 마스커 추측 차단(I1)은 요청 하나 안의 글자만 센다. 값을 여러 입력 요청에 조각으로 나눠 치고 snapshot을 보면 `mask_probe` 없이 엔트로피가 낮은 값(PIN, CVC)을 맞힐 수 있다(§3.7). 9번과 달리 세션 하나 안에서 된다.
17. (해당 없음, J-308로 고침) 에이전트가 넣은 draft 값이 진짜 값과 겹쳐도 진짜 값이 가려진다(§3.7).
18. 넘겨받는 cookie의 범위 검사(`SiteCookie::belongs_to`)는 host의 부모 도메인이면 받는다. 점이 하나라도 있으면 부모로 보므로 `co.kr` 같은 공개 접미사 도메인의 cookie도 통과한다. 공개 접미사 목록을 쓰지 않는다.
19. native host의 "부모가 브라우저인가" 검사는 부모 실행 파일의 경로·번들 이름만 본다. 코드 서명은 확인하지 않는다(§3.12.2).

## 3.12 열린 질문 — 셸을 가진 에이전트와 CLI 평문 경로

Claude Code·Codex 같은 에이전트는 MCP뿐 아니라 **셸**도 쓴다. 같은 OS 사용자로 실행되므로, KeyHarbor CLI에 평문을 출력하는 명령(`vault show`, 평문 `export`)이 있으면 에이전트가 직접 실행해 값을 얻을 수 있다. 인증 기본값이 `none`이라 이 경로를 막을 것이 없다. 그러면 P4가 무너진다.

| 선택지 | 내용 | P4 | 사용자 편의 |
|---|---|---|---|
| (A) CLI 평문 출력 없음 | 평문 보기는 관리 앱 GUI에서만. `export`는 암호화 파일만. CLI에는 `vault add/edit/rm/list`만 | 셸 경로로는 유지 (프로세스 메모리 덤프 등 의도적 공격은 N1) | CLI로 값을 꺼내 쓰는 스크립트는 불가 |
| (B) CLI 평문 출력 허용 | 지금 문서대로 | 셸 에이전트에게는 무너짐 | 높음 |
| (C) CLI 평문 출력은 인증 방식이 `none`이 아닐 때만 | 사용자가 인증을 켜면 CLI `show`도 열림 | 인증을 켜면 유지 | 중간 |

**결정: (A) CLI 평문 출력 없음.** [설계자 판단 — 사용자가 질문에 답하지 않고 구현 진행을 요청해 추천안으로 확정, 2026-10-28. 사용자가 뒤집을 수 있다.] CLI는 `vault add/edit/rm/list/import/export(age 파일)/rotate-*`만 제공한다(`import-env`는 R-52로 없앴다). 평문 보기·복사는 관리 앱 GUI에서만 한다.

### 3.12.1 약화 작업은 사람이 확인한다 (R-35)

(A)는 값을 꺼내는 길을 막지만, 셸 에이전트가 보호 자체를 끄는 길(`vault edit --origin-binding off` 뒤 피싱 페이지에 입력)은 남는다. 그래서 아래 작업은 사람의 확인을 받는다. 판정은 core `weaken::WeakeningOp` 한 곳에 있고, CLI는 `TtyConfirm` 어댑터로, 5단계 관리 앱은 자기 확인 창으로 같은 판정을 쓴다.

| 작업 | 확인이 필요한 경우 | 필요 없는 경우 |
|---|---|---|
| `vault edit` | origin 바인딩 끄기, 지금 목록에 없는 origin 추가, `--otp-allowed on`(꺼져 있던 항목), 만료 연장·제거, 비밀 필드를 `--plain`으로 표시(값이 목록에 보이고 가려지지 않는다) | 바인딩 켜기, origin 빼기, `--otp-allowed off`, 첫 만료 설정·단축, `--secret`으로 되돌리기 |
| `grant add` | 언제나(세션이 그 사이트로 갈 수 있게 된다) | `grant revoke` |
| `unlock` | 잠긴 세션을 다시 치환하게 할 때(§3.8, J-220). 관리 앱은 [다시 허용] 누름이 확인이다 | 잠기지 않은 세션(묻지 않고 거부) |
| `policy` | `allow`(어떤 대상이든), deny 규칙 `rm` | `deny`, allow 규칙 `rm` |
| `settings set` | `audit_enabled false`, `capture_enabled` 변경, `agent_otp true`(§3.8.1), `request_ttl_hours`·`max_drafts`를 기본보다 크게(J-273) | `audit_enabled true`, `agent_otp false`, `default_item_ttl`, 대기 시간(`session_start_seconds` 등) |

stdin과 stderr가 모두 터미널이 아니면 `"<작업> needs confirmation from a person at a terminal (or the admin app)"`으로 거부한다. 터미널이면 `/dev/tty`에 묻고 `yes`만 받는다. §3.1에 쓴 대로 이 경계는 pty 흉내로 우회할 수 있다.

### 3.12.2 사람용 자동 완성 통로 (ADR-0017, R-46)

7단계에서 평문이 금고 밖으로 나가는 길이 하나 늘었다. 사람이 평소 Chrome에서 확장 팝업의 [채우기]를 누르면, native host가 그 사이트의 로그인을 확장에 돌려주고 확장이 그 탭의 최상위 frame에 넣는다.

```mermaid
sequenceDiagram
  participant P as 사람
  participant X as 확장 (팝업)
  participant H as native host
  participant G as guard autofill
  P->>X: [채우기]
  X->>H: autofill_fill {origin, item}
  Note over H: 부모 프로세스가 브라우저 실행 파일인가<br/>(셸에서 띄우면 not_browser)
  H->>G: origin에 정확히 묶인 활성 로그인인가
  G->>P: Touch ID "github.com에 github 로그인을 채웁니다"
  P-->>G: 확인
  G-->>H: 아이디·비밀번호 (사용 기록 value_autofilled)
  H-->>X: filled {username, password} ← 평문이 나가는 유일한 답
  X->>X: 그 탭 최상위 frame의 입력칸에 넣고 잊는다
```

| 막는 것 | 어떻게 | 남는 약점 |
|---|---|---|
| 다른 사이트에 채우기 | guard가 항목의 origin과 요청 origin이 정확히 같을 때만 후보로 둔다. draft·변조·만료 항목은 후보가 아니다. 후보가 아니면 Touch ID를 묻지도 않는다 | 확장이 알려 준 origin을 믿는다(확장은 탭의 URL에서 얻는다) |
| 셸 에이전트가 host를 직접 실행 | `autofill_fill`·`receive_site`·`save_login`과 확장 bridge는 부모 프로세스가 브라우저 앱 번들의 실행 파일일 때만 답한다(`proc_pidpath`). 아니면 `not_browser`(J-299). 전에는 셸 프로세스가 `receive_site`로 사람 없이 grant를 더할 수 있었다 | **약한 경계다.** 부모 실행 파일의 경로와 번들 이름만 본다. 같은 사용자의 프로세스는 `…/Chromium.app/Contents/MacOS/x` 같은 경로를 꾸며 통과할 수 있다. 코드 서명 확인은 아직 하지 않는다. 진짜 브라우저를 띄우고 확장 ID를 흉내 내는 경우도 막지 못한다(N1). 확장 ID는 매니페스트의 공개 키에서 나오므로 비밀이 아니다 |
| 사람 모르게 채우기 | 채울 때마다 Touch ID(없으면 로그인 암호). 잠금 해제 상태를 저장하지 않는다 | 사람이 문구를 읽지 않고 승인할 수 있다 |
| 기록 없이 채우기 | 채운 것마다 `value_autofilled`(항목, origin, 값 없음) | — |

목록(`autofill_list`)은 이름만, 저장(`save_login`)은 값을 받아 draft로 두기만 하므로 Touch ID를 묻지 않는다. 저장도 부모가 브라우저일 때만 받는다(J-299). 저장한 draft는 사람이 앱에서 확정하기 전에는 채우기 후보가 되지 않는다.

host 메모리에서 `filled` 답은 `serde_json::Value`를 거치지 않고 미리 길이를 잰 `Zeroizing` 버퍼에 바로 직렬화한다. `Value`의 문자열은 해제될 때 지워지지 않고, 버퍼가 자라며 재할당되면 옛 바이트가 남기 때문이다(J-160).

## 3.13 ego lite 세션 (ADR-0018)

ego lite 세션은 감독자가 CDP를 혼자 쥐지 않는다. ego 서비스는 SDK를 쓰는 다른 스크립트에게도 같은 브라우저를 준다. 셸이 있는 에이전트는 `ego-browser nodejs`로 KeyHarbor가 채운 입력칸 값을 읽을 수 있다.

```mermaid
flowchart LR
  A["에이전트"] -->|"MCP: placeholder"| G["guard"] -->|"평문"| E["ego lite 입력칸"]
  A -.->|"셸: ego-browser nodejs<br/>page.evaluate()"| E
  linkStyle 2 stroke:#d73a4a,stroke-width:3px
```

- 이 세션에서는 S1(에이전트가 평문을 보지 않는다)을 약속하지 않는다. 사람이 받아들였다(R-47(2)). 마스킹·origin 확인·사용 기록은 그대로 돈다: MCP로 돌아가는 결과에서는 값이 가려진다.
- grant 밖 문서는 막지 못하고 **열린 뒤 `about:blank`로 바꾼다**. ego는 한 Page의 CDP 명령을 하나씩만 처리해서, 문서 요청을 멈춰 세우면(Fetch) 그 탐색이 끝나기를 기다리는 동안 풀어 줄 명령도 줄 뒤에서 기다린다(구현 중 시험으로 확인, J-116). 그 사이 페이지가 잠깐 보이고 그 사이트의 요청은 이미 나갔다. 막는다고 약속하지 않는다.
- `session_list`·앱 세션 카드·사용 기록에 `protection: shared`로 표시한다. 정책으로 막는다: `keyharbor policy deny --agent '*' --resource browser --target ego-lite`.

## 3.14 파일 올리기 (`browser_upload`)

에이전트가 이 Mac의 파일을 사이트에 올리면 그것도 금고 밖으로 나가는 길이다. 그래서 설정 `upload_dirs`(기본 비어 있음, 비면 거절) 안의 정규 파일만, 그 세션의 grant 안 origin에 있는 `input type=file`에만 넣는다. 경로는 심볼릭 링크를 푼 뒤 비교한다. 폴더를 더하는 것은 약화 작업이다(§3.12.1). 사용 기록 `file_uploaded`에는 파일 이름과 origin만 남는다.

## 3.15 브라우저 전용과 그 뒤의 강화 (R-52, J-295–J-306)

값이 가는 곳은 브라우저 페이지 하나다. `keyharbor run`, `env` 종류, `vault import-env`, 실행 중 조회 socket과 그 토큰, 항목 권한 `run_allowed`를 없앴다(R-52). 평문을 받는 프로세스가 감독자와 native host뿐이 되어 T13 계열 위협이 사라졌다. 잃은 것은 셸 명령에 값을 주는 길이다(J-297).

```mermaid
flowchart LR
  vault["금고"] -->|"guard 검사 뒤"| page["브라우저 페이지<br/>(항목의 origin frame)"]
  vault -->|"Touch ID 뒤"| ext["확장 채우기<br/>(§3.12.2)"]
  vault -->|"사람이 누름"| app["관리 앱 보기 · 복사"]
  vault -.-x|"R-52로 제거"| proc["자식 프로세스 환경 · 파일 · 조회 socket"]
  linkStyle 3 stroke:#d73a4a,stroke-width:2px
```

- **옛 `env` 항목**(J-295): 금고를 열 때 `secret` 항목으로 바꾼다. `secret`은 항목의 origin 목록에 있는 frame에만 들어가므로(§3.8) 바꾸면서 새로 열리는 길은 없다. 변조된 `env` 항목은 다시 서명하지 않아 변조로 남는다(07 §7.6.3).
- **메타 MAC**(J-296): 형식은 v5 그대로다. `run_allowed`였던 바이트는 `legacy_run_allowed`로 서명 입력에 남고 아무것도 정하지 않는다.

같은 작업에서 검토로 찾아 고친 것:

| 무엇 | 전 | 지금 | 결정 |
|---|---|---|---|
| selector 문법 (`guard::pep::selector`) | 이스케이프한 따옴표로 검사기와 브라우저가 다른 selector를 읽게 할 수 있었다 | 이스케이프는 식별자 글자만. 따옴표·괄호·쉼표·콜론·공백 이스케이프는 거부 | J-298 |
| native host `receive_site`·`save_login` | 셸 프로세스가 host를 띄워 `receive_site`로 사람 없이 grant를 더할 수 있었다 | 부모가 브라우저 실행 파일이 아니면 `not_browser`. 경로·번들 이름만 보는 약한 경계(§3.12.2) | J-299 |
| 감독자 제어 socket | 요청 줄 길이에 상한이 없었다 | 줄을 1 MiB 상한 안에서만 읽고(넘는 만큼 버퍼에 쌓지 않는다) 넘으면 연결을 끝낸다. 줄 버퍼는 zeroize | J-300 |
| 확장 bridge socket | 묻는 쪽이 보내지 않으면 기다렸다 | 읽기 2초 시간 제한, 4096바이트 상한 | J-300 |
| `receive_site`의 local storage | 탐색 뒤 도착한 문서의 origin을 확인하지 않았다 | 탐색 뒤 main frame의 security origin이 넘겨받은 origin과 같을 때만 복원한다. 다르면 `the site redirected elsewhere; its local storage was not restored`로 실패 | J-301 |
| CDP pipe (`broker/src/cdp/client.rs`) | 메시지 크기에 상한이 없었다. 크기는 페이지가 정하므로 페이지가 감독자의 메모리를 정했다 | 메시지 하나에 256 MiB까지. 넘으면 브라우저 연결을 닫는다 | J-306 |
| 감독자의 폴더 (`supervisor::paths::private_dir`) | 이미 있는 `run/`·`profiles/`·`shots/`는 권한을 그대로 받아들였다 | 있는 폴더도 0700으로 바꾼다 | J-305 |
| 채운 뒤 실패한 입력 (`guard` `browser/fill.rs`·`login.rs`) | 입력이 도중에 실패하거나 origin이 바뀌어도 값이 요소에 남았다 | 요소를 다시 비운다(§3.8) | J-304 |
| 관리 앱 클립보드 | 복사한 값은 타이머로만 지웠다. 그 전에 앱을 끝내면 남았다 | 메뉴 막대에서 종료할 때도 지운다 | J-302 |
| 관리 앱 CSP | `default-src` 등만 | `form-action 'none'; base-uri 'none'; object-src 'none'; frame-ancestors 'none'` 추가 | J-302 |
| 공급망 | Actions를 태그로 참조, 릴리스 워크플로 권한이 넓었다 | Actions를 커밋 SHA로 고정. 릴리스 기본 권한 `contents: read`, 쓰기는 job마다. 태그가 `main` 위에 있는지 태그된 코드를 돌리기 전에 확인. 확장 스토어 비밀은 게시 단계 둘에만, 게시는 `ext-v*` 태그에서만. dependabot이 `/app`·`/app/ui`·`/integrations/browser-extension`도 본다. 플러그인 슬래시 명령은 실제로 돌리는 `keyharbor` 하위 명령만 허용 | J-303 |

고치지 않고 남긴 것은 §3.11의 16–19번이다.
