# Roadmap

단계별 범위와 완료 조건은 [docs/design/05](docs/design/05-roadmap-and-verification.md)가 정본이다. 여기에는 상태만 적는다.

| 단계 | 내용 | 상태 |
|---|---|---|
| 1 | 브라우저 브로커: 감독자가 CDP를 소유하고 브라우저 조작을 MCP 도구로 제공 | **완료 (v0.1.0)** |
| 2 | 로컬 금고: 세 도메인 암호화, Keychain 루트 키, CLI, age 백업, 키 교체 | **완료 (v0.1.0)** |
| 3 | placeholder 치환 입력, 응답 마스킹, 권한 정책, 사용 기록 | **완료 (v0.1.0)** — 다른 사이트 iframe 입력은 이후. `keyharbor run`은 v0.1.0에 들어갔다가 다음 릴리스에서 뺀다(브라우저 전용, R-52) |
| 4 | 사이트별 로그인 상태, 금고 등록 경로(생성·요청·위임 저장·포착, draft), grant, 사이트 넘기기(native host) | **완료 (v0.1.0)** — `session receive`와 끌어다 놓기는 7단계에서 더했다(R-46) |
| 5 | 관리 앱(Tauri): 금고·세션·정책·기록 화면, 보안 입력 창, 메뉴 막대 | **완료** — 홈·확인 대기·세션·항목·기록 보기, 보안 입력 창(항상 위, 화면 캡처 제외), 값 보기, 요청 거절, draft 확정·폐기, 보안 입력 폼, 인계 재개, 정책·설정 화면(약화 변경은 확인 창), 값·placeholder 복사(가린 표시, 설정한 시간 뒤 지우기), 세션 열기·중지·복구, 항목 추가·편집·삭제, 메뉴 막대, 알림, 명령 팔레트(⌘K), 로컬 번들(`.app`·`.dmg`, CLI는 `Contents/Helpers`). 항목 검색·필터(⌘F), 이름 바꾸기·옮기기, 삭제 실행 취소(10초). 인증 방식은 이후(ADR-0017 결정 대기) |
| 6 | Claude Code·Codex 플러그인 (`plugin/`, [docs/plugin.md](docs/plugin.md)) | **완료 (v0.1.0)** |
| 7 | 사람용: Chrome 비밀번호 가져오기, 자동 완성·저장(확장) | **완료** — CSV 가져오기(`vault import-chrome`), `session receive`·`session_wait_site`(에이전트가 넘겨받기를 기다림). 자동 완성(Touch ID)·저장(팝업에서 누를 때만), 앱 세션 카드에 탭 끌어다 놓기(브라우저에서 한 번 더 확인). 자동 완성·저장은 [ADR-0017](docs/design/adr/0017-human-autofill-channel.md)·R-46에 따라 구현 중 |

1–7단계가 v0.3.1까지 릴리스됐다. 웹 페이지의 대표 장면(에이전트가 블로그에 스스로 로그인해 글을 발행하는 흐름)은 지금 동작한다.

v0.3.1 뒤: 값이 가는 곳을 브라우저 페이지 하나로 줄였다(R-52). `keyharbor run`, `vault import-env`, `env` 종류를 없앴고 예전 `env` 항목은 `secret`으로 바뀐다. 다음 릴리스에 들어간다([CHANGELOG](CHANGELOG.md)).
