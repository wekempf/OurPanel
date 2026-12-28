Feature: Appearance on this device
  Scenario: Keep my drawing as a temporary theme expires at midnight
    Given it is the last minute of March in UTC
    And I am viewing Whiteboard on a portrait display
    When I choose Blue ink
    And I draw a line across the middle of the board
    And I choose Spring as my default but use the built-in theme through today
    And I go back from Settings
    And the next day begins
    Then the Spring theme appears
    And the middle of the board has blue ink
