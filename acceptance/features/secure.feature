@secure
Feature: Secure browser fixture
  Scenario: Separate HTTPS paths reach the synthetic dashboard
    Given an isolated browser trusts the fixture authority
    Then the LAN and remote dashboards load directly and the proxy replaces forwarding headers

  Scenario: Reuse a virtual passkey without entering a username
    Given an isolated browser trusts the fixture authority
    When I register a virtual passkey on the secure dashboard
    Then the browser can use that passkey without a username

  Scenario: Reject an unknown authority
    Given an isolated browser does not trust the fixture authority
    Then the browser rejects the dashboard certificate as untrusted

  Scenario: Reject a different hostname
    Given an isolated browser trusts the fixture authority
    Then the browser rejects the certificate for the wrong hostname
