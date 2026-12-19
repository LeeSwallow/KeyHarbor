# browser-use와 함께 쓰기

[browser-use](https://github.com/browser-use/browser-use)는 LLM이 브라우저를 조작하게 하는 Python 라이브러리다. 비밀번호를 넘기는 기본 방법은 `sensitive_data`로, 프롬프트에는 자리표시자만 보이고 값은 browser-use 프로세스 메모리에 있다. KeyHarbor와는 사이트 로그인을 KeyHarbor 세션에 맡기는 방식으로 함께 쓴다. **KeyHarbor 코드 의존성은 추가하지 않는다**(문서만 둔다, 06 J-63).

KeyHarbor는 값을 브라우저 페이지에만 넣는다(R-52). browser-use 에이전트가 쓰는 LLM API 키를 프로세스 환경 변수로 넣어 주던 `keyharbor run`은 없앴다. 그 키는 사용자가 자기 방식으로 준다.

## 사이트 비밀번호는 KeyHarbor 세션에 맡긴다

browser-use가 브라우저를 직접 띄우면 `sensitive_data` 값이 그 프로세스와 페이지 사이를 오간다. KeyHarbor는 값을 감독자 안에서만 풀고, 입력할 frame의 origin·정책·만료·필드 종류를 확인한 뒤에만 넣는다([03 §3.8](../design/03-security-whitepaper.md#38-치환-입력의-origin-확인)). 그래서 로그인 단계는 KeyHarbor MCP 도구로 하고, 나머지 탐색을 browser-use에 맡기는 방식을 권한다.

```mermaid
sequenceDiagram
  participant A as 에이전트 (browser-use 또는 MCP 클라이언트)
  participant K as keyharbor mcp
  participant S as 감독자 (guard)
  participant C as Chrome
  A->>K: browser_login {session, item: "github"}
  K->>S: login
  S->>C: username·password 칸 찾기 → origin·정책·만료 확인 → 입력 → Enter
  S-->>K: {"filled": ["username","password"], "url": …} (값 없음)
  K-->>A: 같은 결과
  A->>K: browser_snapshot / browser_click … (응답은 늘 가려짐)
```

- 로그인 항목은 사이트 origin을 등록해 둔다: `keyharbor vault add github --kind login --origin https://github.com`.
- 에이전트 프롬프트에는 placeholder만 쓴다: `{{secret:github.password}}`. browser-use의 `sensitive_data`에 값을 넣지 않는다.
- 다른 도구가 같은 브라우저를 raw CDP로 붙잡아야 한다면(`keyharbor open … --cdp`) 그 세션은 KeyHarbor의 마스킹·확인을 우회한다(N5). 로그인은 CDP 없는 세션에서 끝내고 쿠키가 있는 상태를 넘기는 편이 낫다.

