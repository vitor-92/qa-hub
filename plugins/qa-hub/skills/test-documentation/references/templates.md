# Templates

Outlines for the three documents, adapted from IEEE 829 and ISO/IEC/IEEE
29119-3. Each section lists the questions it answers. Headings are given in
English and Brazilian Portuguese; the caller's required headings win when
they differ. Risks and open questions are separate fields of the output, so
they are not sections here.

## Test plan / Plano de teste

One release or feature. Answers: what will be tested, how, by whom, when,
and how we know we are done.

1. **Scope / Escopo.** Features and flows in scope, by name. Out of scope,
   each with the reason (not changed, covered elsewhere, accepted risk).
   (IEEE 829: test items, features to be tested, features not to be tested.)
2. **Approach / Abordagem.** Levels and techniques per area: which rules get
   unit or API tests, which flows get end-to-end tests, what is explored
   manually and why. Regression: what is rerun and how it was chosen.
3. **Entry and exit criteria / Critérios de entrada e saída.** Checkable
   conditions to start (build deployed to staging, test data loaded) and to
   finish (all critical cases executed and passed, no open critical or high
   defects, regression suite green). Suspension and resumption criteria if
   relevant. (IEEE 829: item pass/fail criteria, suspension criteria.)
4. **Environments and test data / Ambientes e dados de teste.** Where tests
   run, integrations that are real or simulated, accounts and data sets
   needed, how sensitive data is masked or generated.
5. **Schedule and responsibilities / Cronograma e responsabilidades.** Dates
   or milestones from the input and who owns each activity. If dates were not
   given, say so.
6. **Deliverables / Entregáveis.** Test cases, cycle in QA Hub, automated
   suites, the release test report.

## Test strategy / Estratégia de teste

The product, across releases. Answers: how this product is tested and what
"good enough" means here.

1. **Objectives / Objetivos.** What testing protects for this product
   (money, data, availability, compliance) and what it does not try to do.
2. **Test levels / Níveis de teste.** Unit, integration, API or contract,
   end to end: what belongs at each, who writes it, where it runs. Aim for
   the cheapest level that can prove each behavior.
3. **Test types / Tipos de teste.** Functional, regression, exploratory,
   performance, security, accessibility, usability: which apply, when, and
   with what depth.
4. **Automation approach / Abordagem de automação.** What is automated and
   what stays manual, tools and frameworks, how flaky tests are handled,
   ownership of the suites.
5. **Environments and data / Ambientes e dados.** Environments and their
   purpose, test data strategy (generated, masked, seeded), external
   dependencies and how they are simulated.
6. **Quality gates and metrics / Critérios de qualidade e métricas.** Gates
   in CI and before release, and the few metrics tracked (escaped defects,
   flaky test rate, cycle pass rate) with how each is measured.

## Release test report / Relatório de testes da release

One release or cycle, after testing. Answers: what was tested, what we found,
and can it ship. (IEEE 829 test summary report; 29119-3 test completion
report.)

1. **Scope tested / Escopo testado.** Builds, environments, cycles and
   features covered, as given in the input. What was planned but not tested.
2. **Results / Resultados.** Executions by status (passed, failed, blocked,
   not run) with counts from the data, and percentages computed from them
   with the denominator stated. Results by priority or feature when the data
   allows. A Markdown table is usually clearest.
3. **Defects / Defeitos.** Open defects by severity with ids and titles,
   especially critical and high; defects fixed in the cycle; anything that
   looks like a pattern.
4. **Deviations from the plan / Desvios do plano.** Scope cut, environments
   that were unavailable, blocked cases and why, criteria that were changed.
5. **Release recommendation / Recomendação de liberação.** Go, go with
   conditions, or no-go. Name the exit criteria met and not met, the defects
   that drive the decision, and the conditions (fix, flag, monitoring,
   accepted by whom).
