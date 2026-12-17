Feature: Temporary whiteboard
  A family member can sketch locally and return to the drawing without reloading.

  Scenario: Keep my drawing when I check Today and go back
    Given I am viewing Whiteboard on a portrait display
    When I choose Blue ink
    And I draw a line across the middle of the board
    And I open Today
    Then I should see Today
    When I go back in the browser
    Then the middle of the board has blue ink

  Scenario: Undo an erasure after resizing the board
    Given I am viewing Whiteboard on a portrait display
    When I choose Blue ink
    And I draw a line across the middle of the board
    And I resize to a short landscape display
    And I flip the pen and erase the middle of the board
    Then the middle of the board is blank
    When I undo my last stroke
    Then the middle of the board has blue ink
