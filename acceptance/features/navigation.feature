Feature: Dashboard navigation
  Everyone can switch between the family dashboard and the shared whiteboard.

  Scenario Outline: Open <destination> on a <display> display
    Given I am viewing <start> on a <display> display
    When I open <destination>
    Then I should see <destination>
    And <destination> should be selected in the navigation

    Examples:
      | display   | start      | destination |
      | portrait  | Today      | Whiteboard  |
      | portrait  | Whiteboard | Today       |
      | landscape | Today      | Whiteboard  |
      | landscape | Whiteboard | Today       |

  Scenario: Keep my place when the display changes size
    Given I am viewing Whiteboard on a portrait display
    When I resize to a narrow phone display
    Then I should still be on Whiteboard without a reload
    And both navigation choices should fit across the screen
    When I resize to a short landscape display
    Then I should still be on Whiteboard without a reload
    And both navigation choices should fit across the screen
    When I open Today
    Then I should see Today
    And Today should be selected in the navigation
